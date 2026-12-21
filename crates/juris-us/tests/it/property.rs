//! Capital-loss carry-forward (us.md §13.1), the main-home exclusion and other property (§13.2,
//! §13.3) and a stub first year with year-to-date facts (§3.8 "Stub period"; #109). Every expected
//! amount is worked in the test from us.md's figures (R21).

use std::collections::BTreeMap;

use retirecraft_core::model::account::{Contribution, ContributionRule, Role};
use retirecraft_core::model::event::{Effect, Event, EventCategory, PlannedProperty};
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::stream::{GrowthRule, StreamBoundary};
use retirecraft_core::{
    AccountView, Character, ContributionRequest, IncomeBreakdown, Jurisdiction, PackData, PackEffects, PackState,
    PeriodCtx, PropertySale, PropertyUse, Rules, YearMonth,
};
use retirecraft_juris_us::kinds::{HSA, ROTH_IRA, SIMPLE_IRA, TRAD_401K, TRAD_IRA};
use retirecraft_juris_us::rules::{
    CAPITAL_LOSS_CARRY_HALVED, NO_COST_BASIS, PROPERTY_BASIS_NOT_STEPPED_UP, STUB_YEAR_PRORATED, UsEffects,
    YEAR_TO_DATE_IGNORED, YEAR_TO_DATE_NOT_ASKED, YEAR_TO_DATE_OVER_LIMIT,
};
use retirecraft_juris_us::{UsPack, UsRules};
use serde_json::{Value, json};

use crate::support::{Who, account, ctx, figures, household, joint, person, plan, rules, single};

fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in parts {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

fn rules_for(people: &[Who], status: Value) -> UsRules {
    let people: Vec<Who> = people.iter().map(|w| Who { ..*w }).collect();
    rules(&plan(&household(&people, Some("ca"), Vec::new(), status)))
}

fn alive(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

/// Ends the tax year with `parts` and applies what the pack records.
fn end_year(rules: &UsRules, state: &mut PackState, year: i32, who: &[&str], parts: &IncomeBreakdown) {
    let who = alive(who);
    let effects = rules.end_period(&ctx(year, &who, state), &[], parts).effects;
    rules.apply(state, &effects);
}

fn tax(rules: &UsRules, state: &PackState, year: i32, who: &[&str], parts: &IncomeBreakdown) -> f64 {
    rules.tax(&ctx(year, &alive(who), state), parts).total
}

fn carried(rules: &UsRules, state: &PackState, person: &str) -> f64 {
    rules
        .state_view(state)
        .iter()
        .filter(|l| l.label_key == "Capital loss carried forward" && l.person.as_deref() == Some(person))
        .map(|l| l.value)
        .sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_loss_beyond_3000_is_carried_into_the_next_years_and_used_3000_at_a_time() {
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let mut state = rules.initial_state();
    let year_one = income(&[("ann", Character::PensionTaxable, 50_000.0), ("ann", Character::RealisedGain, -10_000.0)]);
    end_year(&rules, &mut state, 2026, &["ann"], &year_one);
    // §13.1: AGI = 50,000 − 3,000 = 47,000; TI = 47,000 − 16,100 = 30,900; ATI = 30,900 + 3,000 = 33,900,
    // so all $3,000 is used and 10,000 − 3,000 = 7,000 is carried.
    assert!(close(carried(&rules, &state, "ann"), 7_000.0), "{}", carried(&rules, &state, "ann"));

    // The next year's tax is lower than the same income without the carry-forward.
    let plain = income(&[("ann", Character::PensionTaxable, 50_000.0)]);
    let fresh = rules.initial_state();
    assert!(tax(&rules, &state, 2027, &["ann"], &plain) < tax(&rules, &fresh, 2027, &["ann"], &plain));

    let mut left = Vec::new();
    for year in 2027..=2029 {
        end_year(&rules, &mut state, year, &["ann"], &plain);
        left.push(carried(&rules, &state, "ann"));
    }
    // 7,000 − 3,000 = 4,000; then 1,000; then the last 1,000 is used in full.
    assert!(close(left[0], 4_000.0) && close(left[1], 1_000.0) && close(left[2], 0.0), "{left:?}");
}

#[test]
fn a_gain_in_a_later_year_uses_the_carried_loss_first() {
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let mut state = rules.initial_state();
    let loss = income(&[("ann", Character::PensionTaxable, 50_000.0), ("ann", Character::RealisedGain, -10_000.0)]);
    end_year(&rules, &mut state, 2026, &["ann"], &loss);
    let gain = income(&[("ann", Character::PensionTaxable, 50_000.0), ("ann", Character::RealisedGain, 4_000.0)]);
    end_year(&rules, &mut state, 2027, &["ann"], &gain);
    // G = 4,000 − 7,000 = −3,000: all of it is allowed against income, so nothing is left.
    assert!(close(carried(&rules, &state, "ann"), 0.0));
}

#[test]
fn a_year_with_no_taxable_income_uses_none_of_the_3000() {
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let mut state = rules.initial_state();
    let parts = income(&[("ann", Character::PensionTaxable, 10_000.0), ("ann", Character::RealisedGain, -10_000.0)]);
    end_year(&rules, &mut state, 2026, &["ann"], &parts);
    // AGI = 10,000 − 3,000 = 7,000; TI before its floor = 7,000 − 16,100 = −9,100; ATI = −9,100 + 3,000 < 0,
    // so none of the loss is used up and all 10,000 is carried (§13.1 [S50 §1212(b)(2)]).
    assert!(close(carried(&rules, &state, "ann"), 10_000.0));
}

#[test]
fn the_seniors_deduction_is_added_back_in_adjusted_taxable_income() {
    let rules = rules_for(&[person("ann", (1955, 4, 20))], single());
    let mut state = rules.initial_state();
    let parts = income(&[("ann", Character::PensionTaxable, 20_000.0), ("ann", Character::RealisedGain, -10_000.0)]);
    end_year(&rules, &mut state, 2026, &["ann"], &parts);
    // AGI = 17,000; deduction 16,100 + 2,050 = 18,150; seniors 6,000 (below the phase-out).
    // TI before its floor = 17,000 − 18,150 − 6,000 = −7,150. ATI = −7,150 + 3,000 + 6,000 = 1,850 (§9 Q24),
    // so 1,850 is used and 10,000 − 1,850 = 8,150 is carried.
    assert!(close(carried(&rules, &state, "ann"), 8_150.0), "{}", carried(&rules, &state, "ann"));
}

/// The NIIT line's amount, or zero when the return has none.
fn niit(rules: &UsRules, state: &PackState, year: i32, who: &[&str], parts: &IncomeBreakdown) -> f64 {
    let result = rules.tax(&ctx(year, &alive(who), state), parts);
    result.lines.iter().filter(|l| l.label_key == "Net investment income tax").map(|l| l.amount).sum()
}

#[test]
fn a_net_capital_loss_reduces_net_investment_income_by_the_3000_allowed_and_the_carry_counts_next_year() {
    // 26 CFR 1.1411-4(d)(3)(ii), Example 1 (#578; us.md §3.7 [S143]): single, wages $300,000,
    // interest $5,000. Year 1, a net capital loss of $30,000: NII may be reduced by the $3,000 that
    // §1211(b) allows, so NII = 5,000 − 3,000 = 2,000 and NIIT = 3.8% × 2,000 = $76.
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let mut state = rules.initial_state();
    let year_one = income(&[
        ("ann", Character::Earnings, 300_000.0),
        ("ann", Character::Interest, 5_000.0),
        ("ann", Character::RealisedGain, -30_000.0),
    ]);
    let first = niit(&rules, &state, 2026, &["ann"], &year_one);
    assert!(close(first, 76.0), "{first}");
    end_year(&rules, &mut state, 2026, &["ann"], &year_one);
    assert!(close(carried(&rules, &state, "ann"), 27_000.0), "{}", carried(&rules, &state, "ann"));

    // Year 2, a $30,000 gain less the $27,000 carried: NII = 5,000 + 3,000 = 8,000; NIIT = $304.
    let year_two = income(&[
        ("ann", Character::Earnings, 300_000.0),
        ("ann", Character::Interest, 5_000.0),
        ("ann", Character::RealisedGain, 30_000.0),
    ]);
    let second = niit(&rules, &state, 2027, &["ann"], &year_two);
    assert!(close(second, 304.0), "{second}");
}

#[test]
fn a_joint_carry_forward_is_halved_at_a_death_and_says_so() {
    let rules = rules_for(&[person("ann", (1975, 2, 1)), person("ben", (1978, 9, 9))], joint());
    let mut state = rules.initial_state();
    let parts = income(&[("ann", Character::Earnings, 100_000.0), ("ben", Character::RealisedGain, -20_000.0)]);
    end_year(&rules, &mut state, 2026, &["ann", "ben"], &parts);
    // AGI = 97,000; TI = 97,000 − 32,200 = 64,800; 3,000 used, 17,000 carried: 8,500 for each.
    assert!(close(carried(&rules, &state, "ann"), 8_500.0) && close(carried(&rules, &state, "ben"), 8_500.0));

    let both = alive(&["ann", "ben"]);
    let changes = rules.on_death(&ctx(2026, &both, &state), &"ben".to_owned(), &[]);
    rules.apply(&mut state, &changes.effects);
    assert!(changes.warnings.iter().any(|w| w.code == CAPITAL_LOSS_CARRY_HALVED && w.data["lost"] == 8_500.0));
    assert!(close(carried(&rules, &state, "ann"), 8_500.0), "the survivor keeps half");
    assert!(
        rules.state_view(&state).iter().all(|l| l.person.as_deref() != Some("ben")),
        "nothing stays shown under the deceased"
    );
}

fn main_home(owners: &[(&str, f64)], gain: f64, basis: Option<f64>, pack: Value) -> PropertySale {
    PropertySale {
        property: "home".to_owned(),
        usage: PropertyUse::MainHome,
        owners: owners.iter().map(|(p, s)| ((*p).to_owned(), *s)).collect(),
        share: 1.0,
        proceeds: gain + basis.unwrap_or(0.0) + 20_000.0,
        costs: 20_000.0,
        cost_basis: basis,
        pack: PackData(pack),
    }
}

fn taxed(parts: &retirecraft_core::IncomeParts, person: &str) -> f64 {
    parts.parts.iter().filter(|(p, c, _)| p == person && *c == Character::PropertyGain).map(|(_, _, a)| a).sum()
}

#[test]
fn the_main_home_exclusion_covers_a_gain_up_to_250000_for_one_owner() {
    let rules = rules_for(&[person("ann", (1960, 6, 15))], single());
    let state = rules.initial_state();
    let who = alive(&["ann"]);
    let c = ctx(2026, &who, &state);
    // §13.2: gain = proceeds − costs − basis. Below the limit, nothing is taxed.
    let below = rules.property_sale(&c, &main_home(&[("ann", 1.0)], 200_000.0, Some(300_000.0), json!({})));
    assert!(close(taxed(&below, "ann"), 0.0));
    // Above it, the part over 250,000 is a property gain: 400,000 − 250,000 = 150,000.
    let above = rules.property_sale(&c, &main_home(&[("ann", 1.0)], 400_000.0, Some(300_000.0), json!({})));
    assert!(close(taxed(&above, "ann"), 150_000.0), "{:?}", above.parts);
    // A main home sold at a loss gives no loss.
    let loss = rules.property_sale(&c, &main_home(&[("ann", 1.0)], -50_000.0, Some(300_000.0), json!({})));
    assert!(loss.parts.is_empty());
    // Without the ownership and use tests, none is excluded.
    let untested = rules.property_sale(
        &c,
        &main_home(&[("ann", 1.0)], 100_000.0, Some(300_000.0), json!({ "main_home_tests_met": false })),
    );
    assert!(close(taxed(&untested, "ann"), 100_000.0));
}

#[test]
fn a_joint_return_excludes_500000_between_the_owners() {
    let rules = rules_for(&[person("ann", (1960, 6, 15)), person("ben", (1962, 2, 2))], joint());
    let state = rules.initial_state();
    let who = alive(&["ann", "ben"]);
    let c = ctx(2026, &who, &state);
    let owners = [("ann", 0.5), ("ben", 0.5)];
    let within = rules.property_sale(&c, &main_home(&owners, 450_000.0, Some(100_000.0), json!({})));
    assert!(within.parts.is_empty(), "{:?}", within.parts);
    // 700,000 − 500,000 = 200,000 taxed, half on each owner.
    let over = rules.property_sale(&c, &main_home(&owners, 700_000.0, Some(100_000.0), json!({})));
    assert!(close(taxed(&over, "ann"), 100_000.0) && close(taxed(&over, "ben"), 100_000.0), "{:?}", over.parts);
}

#[test]
fn a_second_exclusion_within_two_years_is_refused_and_one_after_that_is_not() {
    let rules = rules_for(&[person("ann", (1960, 6, 15))], single());
    let mut state = rules.initial_state();
    let who = alive(&["ann"]);
    let first =
        rules.property_sale(&ctx(2026, &who, &state), &main_home(&[("ann", 1.0)], 100_000.0, Some(1.0), json!({})));
    rules.apply(&mut state, &first.effects);
    let sale = || main_home(&[("ann", 1.0)], 100_000.0, Some(1.0), json!({}));
    let soon = rules.property_sale(&ctx(2027, &who, &state), &sale());
    assert!(close(taxed(&soon, "ann"), 100_000.0), "barred: the whole gain is taxed");
    let later = rules.property_sale(&ctx(2029, &who, &state), &sale());
    assert!(close(taxed(&later, "ann"), 0.0));
}

#[test]
fn a_surviving_owner_is_taxed_for_the_dead_owners_share_with_the_joint_limit_for_two_years() {
    let rules = rules_for(&[person("ann", (1960, 6, 15)), person("ben", (1962, 2, 2))], joint());
    let mut state = rules.initial_state();
    let both = alive(&["ann", "ben"]);
    let changes = rules.on_death(&ctx(2026, &both, &state), &"ben".to_owned(), &[]);
    rules.apply(&mut state, &changes.effects);
    let survivor = alive(&["ann"]);
    let owners = [("ann", 0.5), ("ben", 0.5)];
    // §121(b)(4): within the 2 years the survivor has 500,000. 700,000 − 500,000 = 200,000, all on Ann.
    let soon = rules.property_sale(&ctx(2027, &survivor, &state), &main_home(&owners, 700_000.0, Some(1.0), json!({})));
    assert!(close(taxed(&soon, "ann"), 200_000.0), "{:?}", soon.parts);
    assert!(soon.parts.iter().all(|(p, _, _)| p == "ann"), "nothing is taxed on the dead owner");
    // After them, 250,000: 700,000 − 250,000 = 450,000.
    let later =
        rules.property_sale(&ctx(2030, &survivor, &state), &main_home(&owners, 700_000.0, Some(1.0), json!({})));
    assert!(close(taxed(&later, "ann"), 450_000.0), "{:?}", later.parts);
}

#[test]
fn a_death_warns_for_each_property_whose_basis_is_not_reset() {
    let mut h =
        household(&[person("ann", (1960, 6, 15)), person("ben", (1962, 2, 2))], Some("ca"), Vec::new(), joint());
    h.properties = serde_json::from_value(json!([{
        "id": "home", "name": "Home", "usage": "MainHome", "owners": [["ann", 0.5], ["ben", 0.5]],
        "observations": [{ "as_of": { "year": 2026, "month": 1 }, "value": 500000.0 }], "cost_basis": 100000.0,
        "growth": "None", "pack": {}
    }]))
    .unwrap();
    let rules = rules(&plan(&h));
    let state = rules.initial_state();
    let both = alive(&["ann", "ben"]);
    let changes = rules.on_death(&ctx(2026, &both, &state), &"ben".to_owned(), &[]);
    assert!(changes.warnings.iter().any(|w| w.code == PROPERTY_BASIS_NOT_STEPPED_UP && w.data["property"] == "home"));
}

#[test]
fn another_property_s_loss_counts_only_if_it_is_held_for_investment_or_rent() {
    let rules = rules_for(&[person("ann", (1960, 6, 15))], single());
    let state = rules.initial_state();
    let who = alive(&["ann"]);
    let c = ctx(2026, &who, &state);
    let sale =
        |pack, basis| PropertySale { usage: PropertyUse::Other, ..main_home(&[("ann", 1.0)], -30_000.0, basis, pack) };
    let personal = rules.property_sale(&c, &sale(json!({}), Some(100_000.0)));
    assert!(personal.parts.is_empty());
    let rental = rules.property_sale(&c, &sale(json!({ "investment_or_rental": true }), Some(100_000.0)));
    assert!(close(taxed(&rental, "ann"), -30_000.0), "{:?}", rental.parts);
    // No basis: taken as nil, with a warning, so the gain is the whole net proceeds.
    let unknown = rules.property_sale(&c, &PropertySale { proceeds: 80_000.0, ..sale(json!({}), None) });
    assert!(unknown.warnings.iter().any(|w| w.code == NO_COST_BASIS));
    assert!(close(taxed(&unknown, "ann"), 60_000.0), "{:?}", unknown.parts);
}

/// Ann (born 1980), single, whose plan starts in July 2026, with `year_to_date` if given.
fn stub_rules(ytd: Option<Value>, birth: (i32, u8, u8)) -> UsRules {
    let mut p = plan(&household(&[person("ann", birth)], Some("ca"), Vec::new(), single()));
    p.start = YearMonth { year: 2026, month: 7 };
    if let (Some(ytd), Some(first)) = (ytd, p.people.first_mut()) {
        first.person.pack = PackData(json!({ "year_to_date": ytd }));
    }
    rules(&p)
}

fn stub_ctx<'a>(alive: &'a [String], state: &'a PackState) -> PeriodCtx<'a> {
    PeriodCtx { fraction: 0.5, start: YearMonth { year: 2026, month: 7 }, ..ctx(2026, alive, state) }
}

#[test]
fn a_stub_year_with_year_to_date_facts_uses_the_whole_years_figures_with_them_counted_first() {
    let who = alive(&["ann"]);
    let pension = income(&[("ann", Character::PensionTaxable, 40_000.0)]);
    let without = stub_rules(None, (1980, 6, 15));
    let state = without.initial_state();
    // §3.8: halved figures, as in the proration test: 4,385.
    assert!(close(without.tax(&stub_ctx(&who, &state), &pension).total, 4_385.0));
    assert!(without.entitlement_streams().warnings.iter().any(|w| w.code == STUB_YEAR_PRORATED));

    let with = stub_rules(Some(json!({ "pensions_and_withdrawals": 40_000.0 })), (1980, 6, 15));
    let state = with.initial_state();
    // 40,000 so far + 40,000 in the plan = 80,000 on the whole year's figures. Standard deduction
    // 16,100 (§3.4), so TI = 63,900; tax = 5,800 + 22% × (63,900 − 50,400) = 5,800 + 2,970 = 8,770.
    assert!(close(with.tax(&stub_ctx(&who, &state), &pension).total, 8_770.0));
    assert!(!with.entitlement_streams().warnings.iter().any(|w| w.code == STUB_YEAR_PRORATED));
    // Tax already paid comes off: 8,770 − 3,000 = 5,770, and the lines still add up.
    let paid =
        stub_rules(Some(json!({ "pensions_and_withdrawals": 40_000.0, "federal_tax_paid": 3_000.0 })), (1980, 6, 15));
    let state = paid.initial_state();
    let result = paid.tax(&stub_ctx(&who, &state), &pension);
    assert!(close(result.total, 5_770.0));
    assert!(close(result.lines.iter().map(|l| l.amount).sum::<f64>(), result.total));
}

#[test]
fn year_to_date_distributions_reduce_the_stub_years_required_distribution_and_say_so() {
    let (id, owner, kind, pack) = ("ira".to_owned(), "ann".to_owned(), TRAD_IRA.to_owned(), PackData::default());
    let ira = |balance| AccountView {
        id: &id,
        owner: &owner,
        kind: &kind,
        role: Role::PreTaxPension,
        balance,
        cost_basis: None,
        pack: &pack,
    };
    let required = |ytd: Option<Value>| {
        let rules = stub_rules(ytd, (1953, 6, 15));
        let state = rules.initial_state();
        let who = alive(&["ann"]);
        let out = rules.required_withdrawals(&stub_ctx(&who, &state), &[ira(100_000.0)]);
        out.first().map_or(0.0, |(_, a)| *a)
    };
    let whole = required(None);
    assert!(whole > 1_000.0);
    // §5.3, §9 Q12: the year's amount less what was taken.
    assert!(close(required(Some(json!({ "ira_distributions_taken": 1_000.0 }))), whole - 1_000.0));
    assert!(close(required(Some(json!({ "ira_distributions_taken": 1.0e9 }))), 0.0));
    // Plan distributions satisfy only the plan's requirement, not the IRA's.
    assert!(close(required(Some(json!({ "plan_distributions_taken": 1.0e9 }))), whole));
}

#[test]
fn year_to_date_contributions_use_up_the_years_limits() {
    let rules = stub_rules(Some(json!({ "pre_tax_deferrals": 20_000.0 })), (1980, 6, 15));
    let line = rules
        .state_view(&rules.initial_state())
        .into_iter()
        .find(|l| l.label_key == "Elective deferrals this year")
        .map(|l| l.value);
    assert_eq!(line, Some(20_000.0));
}

#[test]
fn year_to_date_facts_for_a_whole_year_are_ignored_with_a_warning() {
    let mut p = plan(&household(&[person("ann", (1980, 6, 15))], Some("ca"), Vec::new(), single()));
    if let Some(first) = p.people.first_mut() {
        first.person.pack = PackData(json!({ "year_to_date": { "interest": 5.0 } }));
    }
    let rules = rules(&p);
    assert!(rules.entitlement_streams().warnings.iter().any(|w| w.code == YEAR_TO_DATE_IGNORED));
    let who = alive(&["ann"]);
    let state = rules.initial_state();
    let c = ctx(2026, &who, &state);
    assert!(close(rules.tax(&c, &income(&[])).total, 0.0), "the interest is not counted");
}

#[test]
fn a_loss_carried_in_from_before_the_plan_is_used_in_its_first_year() {
    let mut p = plan(&household(&[person("ann", (1980, 6, 15))], Some("ca"), Vec::new(), single()));
    if let Some(first) = p.people.first_mut() {
        first.person.pack = PackData(json!({ "capital_loss_carryforward": 8_000.0 }));
    }
    let rules = rules(&p);
    let mut state = rules.initial_state();
    assert!(close(carried(&rules, &state, "ann"), 8_000.0));
    let parts = income(&[("ann", Character::PensionTaxable, 50_000.0)]);
    // G = −8,000: 3,000 is allowed, so tax is lower than without it, and 5,000 is carried on.
    let plain = rules_for(&[person("ann", (1980, 6, 15))], single());
    assert!(tax(&rules, &state, 2026, &["ann"], &parts) < tax(&plain, &plain.initial_state(), 2026, &["ann"], &parts));
    end_year(&rules, &mut state, 2026, &["ann"], &parts);
    assert!(close(carried(&rules, &state, "ann"), 5_000.0));
}

/// Ann (born in `birth`) with `accounts`, starting July 2026, with `ytd` as her year-to-date facts.
fn stub_plan(birth: (i32, u8, u8), accounts: Vec<Value>, ytd: Value) -> Plan {
    let mut p = plan(&household(&[person("ann", birth)], Some("tx"), accounts, single()));
    p.start = YearMonth { year: 2026, month: 7 };
    if let Some(first) = p.people.first_mut() {
        first.person.pack = PackData(json!({ "year_to_date": ytd }));
    }
    p
}

fn second_half() -> (YearMonth, YearMonth) {
    (YearMonth { year: 2026, month: 7 }, YearMonth { year: 2026, month: 12 })
}

fn view<'a>(id: &'a String, owner: &'a String, kind: &'a String, pack: &'a PackData) -> AccountView<'a> {
    AccountView { id, owner, kind, role: Role::Other, balance: 0.0, cost_basis: None, pack }
}

#[test]
fn year_to_date_hsa_contributions_are_counted_against_the_whole_years_limit() {
    // §11.6: self-only, 2026: $4,400 for twelve months of coverage. With $2,000 paid before the plan
    // starts in July, the room is 4,400 − 2,000 = 2,400, not the six months' 2,200 less 2,000.
    let hsa = account("h", "ann", HSA, "HealthWrapper", 0.0, json!({ "coverage": "self_only", "hdhp_coverage": true }));
    let r = rules(&stub_plan((1981, 5, 1), vec![hsa], json!({ "hsa_contributions": 2_000.0 })));
    let (id, owner, kind, pack) = ("h".to_owned(), "ann".to_owned(), HSA.to_owned(), PackData::default());
    let state = r.initial_state();
    let who = alive(&["ann"]);
    let max =
        r.contribution_maximum(&stub_ctx(&who, &state), &income(&[]), &view(&id, &owner, &kind, &pack), second_half());
    assert!(max.is_some_and(|m| close(m, 2_400.0)), "{max:?}");
}

#[test]
fn a_flat_contribution_in_a_stub_year_is_scaled_by_the_periods_fraction_for_the_maximum() {
    // §11.8: a flat $12,000 a year to one 401(k), for the half year the plan covers: 6,000, as the
    // core scales it. A PackMaximum 401(k) beside it has 24,500 − 6,000 = 18,500 of the year's limit.
    let accounts = vec![
        account("k", "ann", TRAD_401K, "PreTaxPension", 0.0, json!({})),
        account("s", "ann", TRAD_401K, "PreTaxPension", 0.0, json!({})),
    ];
    let mut p = stub_plan((1981, 5, 1), accounts, json!({}));
    for (id, rule) in [
        ("k", ContributionRule::FlatAmount { amount: 12_000.0, growth: GrowthRule::None }),
        ("s", ContributionRule::PackMaximum),
    ] {
        if let Some(a) = p.accounts.iter_mut().find(|a| a.account.id == id) {
            a.policy.contributions.push(Contribution {
                id: id.to_owned(),
                name: id.to_owned(),
                rule,
                start: StreamBoundary::PlanStart,
                end: StreamBoundary::PlanEnd,
            });
        }
    }
    let r = rules(&p);
    let (id, owner, kind, pack) = ("s".to_owned(), "ann".to_owned(), TRAD_401K.to_owned(), PackData::default());
    let state = r.initial_state();
    let who = alive(&["ann"]);
    let pay = income(&[("ann", Character::Earnings, 100_000.0)]);
    let max = r.contribution_maximum(&stub_ctx(&who, &state), &pay, &view(&id, &owner, &kind, &pack), second_half());
    assert!(max.is_some_and(|m| close(m, 18_500.0)), "{max:?}");
}

#[test]
fn wages_to_date_let_an_ira_contribution_in_a_period_with_no_earnings() {
    // §11.4: an IRA contribution is within pay. Ann earned 30,000 before the plan started and has
    // none after, so 5,000 is within pay; with no year-to-date wages nothing is.
    let paid = |ytd: Value| {
        let ira = account("i", "ann", ROTH_IRA, "TaxFreeWrapper", 0.0, json!({}));
        let r = rules(&stub_plan((1981, 5, 1), vec![ira], ytd));
        let (id, owner, kind, pack) = ("i".to_owned(), "ann".to_owned(), ROTH_IRA.to_owned(), PackData::default());
        let state = r.initial_state();
        let who = alive(&["ann"]);
        let request =
            ContributionRequest { account: id.clone(), employee: 5_000.0, employer: 0.0, months: second_half() };
        let out = r.contribute(&stub_ctx(&who, &state), &income(&[]), &[view(&id, &owner, &kind, &pack)], &[request]);
        out.first().map_or(0.0, |o| o.to_pot)
    };
    assert!(close(paid(json!({ "earnings": 30_000.0 })), 5_000.0));
    assert!(close(paid(json!({})), 0.0));
}

#[test]
fn year_to_date_facts_that_cannot_be_right_or_leave_a_limit_unseeded_say_so() {
    let simple = account("s", "ann", SIMPLE_IRA, "PreTaxPension", 0.0, json!({}));
    let r = rules(&stub_plan(
        (1981, 5, 1),
        vec![simple],
        // Under 50, so no catch-up: 30,000 is over the 24,500 limit. 3,000 of distributions are more
        // than the 1,000 of withdrawals given.
        json!({ "pre_tax_deferrals": 30_000.0, "ira_distributions_taken": 3_000.0, "pensions_and_withdrawals": 1_000.0 }),
    ));
    let warnings = r.entitlement_streams().warnings;
    let has = |code: &str| warnings.iter().any(|w| w.code == code);
    assert!(has(YEAR_TO_DATE_OVER_LIMIT), "{warnings:?}");
    assert!(has(YEAR_TO_DATE_NOT_ASKED));
}

#[test]
fn a_joint_carry_forward_is_entered_once_and_split_between_the_two() {
    let mut h = household(&[person("ann", (1975, 2, 1)), person("ben", (1978, 9, 9))], Some("ca"), Vec::new(), joint());
    let set = |h: &mut retirecraft_core::model::household::Household, who: usize, amount: f64| {
        if let Some(p) = h.people.get_mut(who) {
            p.pack = PackData(json!({ "capital_loss_carryforward": amount }));
        }
    };
    set(&mut h, 0, 8_000.0);
    assert!(UsPack::new().validate(&plan(&h), &figures()).is_empty());
    let rules = rules(&plan(&h));
    let mut state = rules.initial_state();
    assert!(close(carried(&rules, &state, "ann"), 4_000.0) && close(carried(&rules, &state, "ben"), 4_000.0));
    let both = alive(&["ann", "ben"]);
    let changes = rules.on_death(&ctx(2026, &both, &state), &"ben".to_owned(), &[]);
    rules.apply(&mut state, &changes.effects);
    assert!(close(carried(&rules, &state, "ann"), 4_000.0), "the survivor keeps half");
    assert!(changes.warnings.iter().any(|w| w.code == CAPITAL_LOSS_CARRY_HALVED && w.data["lost"] == 4_000.0));

    set(&mut h, 1, 1_000.0);
    let found = UsPack::new().validate(&plan(&h), &figures());
    assert!(found.iter().any(|i| i.code == "us.capital_loss_carryforward_entered_twice"
        && i.path == "people[1].person.pack.capital_loss_carryforward"));
}

#[test]
fn a_step_up_warning_covers_a_property_bought_by_an_event() {
    let mut p =
        plan(&household(&[person("ann", (1960, 6, 15)), person("ben", (1962, 2, 2))], Some("ca"), Vec::new(), joint()));
    p.events.push(Event {
        id: "buy".to_owned(),
        name: "Buy".to_owned(),
        category: EventCategory::Debt,
        about: None,
        start: StreamBoundary::Date(YearMonth { year: 2028, month: 1 }),
        end: None,
        effects: vec![Effect::BuyProperty {
            property: PlannedProperty {
                id: "cabin".to_owned(),
                name: "Cabin".to_owned(),
                usage: PropertyUse::Other,
                owners: vec![("ann".to_owned(), 0.5), ("ben".to_owned(), 0.5)],
                growth: GrowthRule::None,
                pack: PackData::default(),
            },
            price: 100_000.0,
            costs: 0.0,
            from: None,
            loan: None,
        }],
        note: String::new(),
    });
    let rules = rules(&p);
    let state = rules.initial_state();
    let both = alive(&["ann", "ben"]);
    let changes = rules.on_death(&ctx(2030, &both, &state), &"ben".to_owned(), &[]);
    assert!(changes.warnings.iter().any(|w| w.code == PROPERTY_BASIS_NOT_STEPPED_UP && w.data["property"] == "cabin"));
}

#[test]
fn only_some_people_with_year_to_date_facts_leaves_the_stub_prorated_and_names_who_is_missing() {
    let mut p = plan(&household(
        &[person("ann", (1980, 6, 15)), person("ben", (1981, 6, 15))],
        Some("ca"),
        Vec::new(),
        single(),
    ));
    p.start = YearMonth { year: 2026, month: 7 };
    if let Some(first) = p.people.first_mut() {
        first.person.pack = PackData(json!({ "year_to_date": {} }));
    }
    let warnings = rules(&p).entitlement_streams().warnings;
    let stub = warnings.iter().find(|w| w.code == STUB_YEAR_PRORATED);
    assert!(stub.is_some_and(|w| w.data["year_to_date_missing"] == json!(["ben"])), "{warnings:?}");
}

#[test]
fn tax_paid_above_the_years_tax_leaves_nothing_to_pay_and_no_refund() {
    let r = stub_rules(Some(json!({ "federal_tax_paid": 50_000.0 })), (1980, 6, 15));
    let state = r.initial_state();
    let who = alive(&["ann"]);
    let result = r.tax(&stub_ctx(&who, &state), &income(&[("ann", Character::PensionTaxable, 40_000.0)]));
    assert!(close(result.total, 0.0), "{}", result.total);
    assert!(close(result.lines.iter().map(|l| l.amount).sum::<f64>(), 0.0));
}

#[test]
fn on_a_joint_return_a_barred_spouse_leaves_250000_and_takes_no_new_exclusion() {
    let rules = rules_for(&[person("ann", (1960, 6, 15)), person("ben", (1962, 2, 2))], joint());
    let mut state = rules.initial_state();
    rules.apply(
        &mut state,
        &PackEffects::new(UsEffects { exclusion_year: vec![("ben".to_owned(), 2026)], ..UsEffects::default() }),
    );
    let who = alive(&["ann", "ben"]);
    let owners = [("ann", 0.5), ("ben", 0.5)];
    let sale = rules.property_sale(&ctx(2027, &who, &state), &main_home(&owners, 700_000.0, Some(1.0), json!({})));
    // §121(b)(2): Ben is barred, so only Ann's 250,000 applies: 700,000 − 250,000 = 450,000, half each.
    assert!(close(taxed(&sale, "ann"), 225_000.0) && close(taxed(&sale, "ben"), 225_000.0), "{:?}", sale.parts);
    rules.apply(&mut state, &sale.effects);
    let view = rules.state_view(&state);
    let years: Vec<(&str, f64)> = view
        .iter()
        .filter(|l| l.label_key == "Tax year of the last main-home exclusion")
        .filter_map(|l| Some((l.person.as_deref()?, l.value)))
        .collect();
    assert!(years.contains(&("ann", 2027.0)) && years.contains(&("ben", 2026.0)), "{years:?}");
}

#[test]
fn wages_to_date_make_no_room_for_deferrals_in_a_period_with_no_pay() {
    // §11.1: a deferral comes out of pay the period pays. Ann retires in May, the plan starts in July,
    // and she has earned 60,000 and deferred 10,000 so far. The wages to date only cover the 10,000
    // already deferred, so a PackMaximum 401(k) has no room in a stub with no earnings.
    let k = account("k", "ann", TRAD_401K, "PreTaxPension", 0.0, json!({}));
    let who = Who { retires: (2026, 5), ..person("ann", (1961, 5, 1)) };
    let mut p = plan(&household(&[who], Some("tx"), vec![k], single()));
    p.start = YearMonth { year: 2026, month: 7 };
    if let Some(first) = p.people.first_mut() {
        first.person.pack =
            PackData(json!({ "year_to_date": { "earnings": 60_000.0, "pre_tax_deferrals": 10_000.0 } }));
    }
    let r = rules(&p);
    let (id, owner, kind, pack) = ("k".to_owned(), "ann".to_owned(), TRAD_401K.to_owned(), PackData::default());
    let state = r.initial_state();
    let who = alive(&["ann"]);
    let max =
        r.contribution_maximum(&stub_ctx(&who, &state), &income(&[]), &view(&id, &owner, &kind, &pack), second_half());
    assert!(max.is_some_and(|m| close(m, 0.0)), "{max:?}");
}

#[test]
fn the_415c_room_counts_the_wages_to_date() {
    // §11.2: the lesser of $72,000 and pay, less additions so far. Pay is 50,000 to date plus 50,000
    // in the stub, so 72,000 − 20,000 deferred = 52,000 (not 50,000 − 20,000 = 30,000). The employer
    // asks 120% of the stub's 50,000 = 60,000, so 8,000 is refused.
    let k = account("k", "ann", TRAD_401K, "PreTaxPension", 0.0, json!({}));
    let mut p = stub_plan((1981, 5, 1), vec![k], json!({ "earnings": 50_000.0, "pre_tax_deferrals": 20_000.0 }));
    if let Some(a) = p.accounts.first_mut() {
        a.policy.employer =
            Some(retirecraft_core::model::account::EmployerRule { fixed_percent: 1.2, tiers: Vec::new() });
    }
    let r = rules(&p);
    let (id, owner, kind, pack) = ("k".to_owned(), "ann".to_owned(), TRAD_401K.to_owned(), PackData::default());
    let state = r.initial_state();
    let who = alive(&["ann"]);
    let request = ContributionRequest { account: id.clone(), employee: 0.0, employer: 60_000.0, months: second_half() };
    let pay = income(&[("ann", Character::Earnings, 50_000.0)]);
    let out = r.contribute(&stub_ctx(&who, &state), &pay, &[view(&id, &owner, &kind, &pack)], &[request]);
    let room = out.first().and_then(|o| o.warnings.iter().find(|w| w.code == "us.annual_additions_limit"));
    assert!(room.is_some_and(|w| w.data["room"] == 52_000.0 && w.data["refused"] == 8_000.0), "{out:?}");
}

#[test]
fn a_family_hsa_limit_is_checked_once_for_the_household() {
    // §11.6: one family limit, 8,750 in 2026. Each spouse's 5,000 is under it; together they are over.
    let hsa = |id: &str, owner: &str| {
        account(id, owner, HSA, "HealthWrapper", 0.0, json!({ "coverage": "family", "hdhp_coverage": true }))
    };
    let mut p = plan(&household(
        &[person("ann", (1981, 5, 1)), person("ben", (1982, 5, 1))],
        Some("tx"),
        vec![hsa("a", "ann"), hsa("b", "ben")],
        joint(),
    ));
    p.start = YearMonth { year: 2026, month: 7 };
    for member in &mut p.people {
        member.person.pack = PackData(json!({ "year_to_date": { "hsa_contributions": 5_000.0 } }));
    }
    let warnings = rules(&p).entitlement_streams().warnings;
    let over: Vec<_> = warnings.iter().filter(|w| w.code == YEAR_TO_DATE_OVER_LIMIT).collect();
    assert!(over.len() == 1 && over[0].data["what"] == "hsa_family", "{warnings:?}");
}

#[test]
fn a_zero_carry_forward_is_not_entered_twice() {
    let mut h = household(&[person("ann", (1975, 2, 1)), person("ben", (1978, 9, 9))], Some("ca"), Vec::new(), joint());
    for (who, amount) in [(0, 8_000.0), (1, 0.0)] {
        if let Some(p) = h.people.get_mut(who) {
            p.pack = PackData(json!({ "capital_loss_carryforward": amount }));
        }
    }
    assert!(UsPack::new().validate(&plan(&h), &figures()).is_empty());
}
