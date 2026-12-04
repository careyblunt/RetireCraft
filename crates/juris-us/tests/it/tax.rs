//! Federal income tax (us.md §3, #80). Every expected amount is worked step by step in the test
//! from the 2026 figures us.md gives (§3.2 rate schedules, §3.4 standard deduction, §3.5 gains
//! limits, §3.6 seniors deduction, §3.7 NIIT; all from [S1], [S8], [S11]) and the order of
//! operations in §3.8, with the §3.5 worksheet for gains (R21). The schedule is used at every
//! income, never the Tax Table (§3.3).

use std::collections::BTreeMap;

use retirecraft_core::model::account::Role;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{
    AccountView, Character, Date, IncomeBreakdown, PackData, PackState, PeriodCtx, Rules, TaxResult, YearMonth,
};
use retirecraft_juris_us::kinds::ROTH_IRA;
use retirecraft_juris_us::rules::{EARLY_DISTRIBUTION, PersonFacts, STUB_YEAR_PRORATED};
use retirecraft_juris_us::{UsPack, UsRules};
use serde_json::json;

use crate::support::{Who, account, ctx, figures, household, joint, person, plan, rules, single};

/// Income for each person: (person, character, amount).
fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in parts {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

/// A household of `people` filing with `status`, and its rules at 2.5% inflation.
fn rules_for(people: &[Who], status: serde_json::Value) -> UsRules {
    let people: Vec<Who> = people.iter().map(|w| Who { ..*w }).collect();
    rules(&plan(&household(&people, Some("ca"), Vec::new(), status)))
}

fn tax_2026(rules: &UsRules, alive: &[&str], income: &IncomeBreakdown) -> TaxResult {
    let alive: Vec<String> = alive.iter().map(|s| (*s).to_owned()).collect();
    let state = rules.initial_state();
    rules.tax(&ctx(2026, &alive, &state), income)
}

fn line<'a>(result: &'a TaxResult, label: &str) -> Option<&'a retirecraft_core::TaxLine> {
    result.lines.iter().find(|l| l.label_key == label)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The lines' tax adds up to the total, so the inspector shows where every dollar came from.
fn lines_add_up(result: &TaxResult) -> bool {
    close(result.lines.iter().map(|l| l.amount).sum::<f64>(), result.total)
}

#[test]
fn a_single_filer_under_65_pays_by_the_single_schedule_after_the_standard_deduction() {
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let result = tax_2026(&rules, &["ann"], &income(&[("ann", Character::PensionTaxable, 80_000.0)]));
    // §3.4: standard deduction $16,100. TI = 80,000 − 16,100 = 63,900.
    // §3.2 single: $5,800 + 22% × (63,900 − 50,400) = 5,800 + 2,970 = $8,770.
    assert!(close(result.total, 8_770.0), "{}", result.total);
    assert!(lines_add_up(&result));
    assert!(result.lines.iter().all(|l| l.person.as_deref() == Some("ann")), "a single return is the person's");
}

#[test]
fn a_joint_return_adds_both_people_and_uses_the_joint_schedule() {
    let rules = rules_for(&[person("ann", (1975, 2, 1)), person("ben", (1978, 9, 9))], joint());
    let earnings = income(&[("ann", Character::Earnings, 90_000.0), ("ben", Character::Earnings, 60_000.0)]);
    let result = tax_2026(&rules, &["ann", "ben"], &earnings);
    // §3.4: joint standard deduction $32,200. TI = 150,000 − 32,200 = 117,800.
    // §3.2 joint: $11,600 + 22% × (117,800 − 100,800) = 11,600 + 3,740 = $15,340.
    assert!(close(result.total, 15_340.0), "{}", result.total);
    assert!(lines_add_up(&result));
    assert!(result.lines.iter().all(|l| l.person.is_none()), "a joint return is the household's");
    assert_eq!(result.margins.get("ann"), result.margins.get("ben"), "both carry the same margin");
}

#[test]
fn a_single_filer_over_65_gets_the_addition_and_a_seniors_deduction_in_its_phase_out() {
    let rules = rules_for(&[person("ann", (1955, 4, 20))], single());
    let result = tax_2026(&rules, &["ann"], &income(&[("ann", Character::PensionTaxable, 100_000.0)]));
    // §3.4: 16,100 + 2,050 (unmarried, 65 or over) = 18,150.
    // §3.6: 6,000 − 6% × (100,000 − 75,000) = 6,000 − 1,500 = 4,500.
    // TI = 100,000 − 18,150 − 4,500 = 77,350. §3.2: 5,800 + 22% × (77,350 − 50,400) = 5,800 + 5,929.
    assert!(close(result.total, 11_729.0), "{}", result.total);
    assert!(line(&result, "Federal deduction for seniors").is_some_and(|l| close(l.base, 4_500.0)));
    // §3.6: in the phase-out the marginal rate is the bracket rate × 1.06 = 23.32%. It holds until
    // TI reaches the 24% bracket at 105,700: (105,700 − 77,350) / 1.06 more income.
    let margin = result.margins.get("ann").copied().unwrap();
    assert!((margin.marginal_rate - 0.22 * 1.06).abs() < 1e-6, "{margin:?}");
    let to_next = (105_700.0 - 77_350.0) / 1.06;
    assert!(margin.next_threshold.is_some_and(|t| (t - to_next).abs() < 0.01), "{margin:?}");
}

#[test]
fn a_joint_couple_both_over_65_lose_twelve_cents_of_deduction_a_dollar_in_the_phase_out() {
    let rules = rules_for(&[person("ann", (1955, 4, 20)), person("ben", (1957, 11, 3))], joint());
    let result = tax_2026(&rules, &["ann", "ben"], &income(&[("ann", Character::PensionTaxable, 200_000.0)]));
    // §3.4: 32,200 + 2 × 1,650 = 35,500. §3.6: 2 × (6,000 − 6% × (200,000 − 150,000)) = 2 × 3,000.
    // TI = 200,000 − 35,500 − 6,000 = 158,500. §3.2: 11,600 + 22% × (158,500 − 100,800) = 11,600 + 12,694.
    assert!(close(result.total, 24_294.0), "{}", result.total);
    // §3.6: "22% × 1.12 = 24.64% between $150,000 and $250,000 of joint MAGI".
    let margin = result.margins.get("ben").copied().unwrap();
    assert!((margin.marginal_rate - 0.2464).abs() < 1e-6, "{margin:?}");
}

#[test]
fn gains_fill_the_zero_band_left_above_ordinary_income_and_the_rest_is_taxed_at_15() {
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let parts = income(&[("ann", Character::Earnings, 40_000.0), ("ann", Character::RealisedGain, 30_000.0)]);
    let result = tax_2026(&rules, &["ann"], &parts);
    // §3.5 worksheet, single, Z = 49,450, F = 545,500. AGI 70,000; TI = 70,000 − 16,100 = 53,900.
    // P = 30,000; O = 53,900 − 30,000 = 23,900; A = 30,000.
    // z = min(53,900, 49,450) − min(23,900, 49,450) = 49,450 − 23,900 = 25,550.
    // f = min(30,000 − 25,550, max(0, min(53,900, 545,500) − (23,900 + 25,550))) = min(4,450, 4,450) = 4,450; t = 0.
    // T(O) = 1,240 + 12% × (23,900 − 12,400) = 2,620. Worksheet = 2,620 + 15% × 4,450 = 3,287.50.
    // T(TI) = 5,800 + 22% × (53,900 − 50,400) = 6,570, more, so the worksheet stands.
    assert!(close(result.total, 3_287.5), "{}", result.total);
    assert!(
        line(&result, "Federal tax on gains and qualified dividends at 0%").is_some_and(|l| close(l.base, 25_550.0))
    );
    assert!(
        line(&result, "Federal tax on gains and qualified dividends at 15%").is_some_and(|l| close(l.base, 4_450.0))
    );
    assert!(lines_add_up(&result));
    // §3.5: a dollar more of ordinary income is taxed at 12% and pushes a dollar of gain from 0% to 15%.
    let margin = result.margins.get("ann").copied().unwrap();
    assert!((margin.marginal_rate - 0.27).abs() < 1e-6, "{margin:?}");
}

#[test]
fn the_niit_falls_on_the_lesser_of_investment_income_and_magi_over_the_threshold() {
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let parts = income(&[
        ("ann", Character::Earnings, 180_000.0),
        ("ann", Character::Interest, 10_000.0),
        ("ann", Character::RealisedGain, 30_000.0),
    ]);
    let result = tax_2026(&rules, &["ann"], &parts);
    // §3.7: MAGI = AGI = 220,000; over the $200,000 single threshold by 20,000; NII = 10,000 +
    // 30,000 = 40,000. NIIT = 3.8% × 20,000 = 760.
    assert!(
        line(&result, "Net investment income tax").is_some_and(|l| close(l.base, 20_000.0) && close(l.amount, 760.0))
    );
    // Regular tax (§3.5): TI = 220,000 − 16,100 = 203,900; O = 173,900; A = 30,000; z = 0 (O is
    // past Z); f = min(30,000, 203,900 − 173,900) = 30,000. T(O) = 17,966 + 24% × (173,900 −
    // 105,700) = 34,334. Worksheet = 34,334 + 4,500 = 38,834 < T(TI) = 41,024 + 32% × 2,125 = 41,704.
    assert!(close(result.total, 38_834.0 + 760.0), "{}", result.total);
    assert!(lines_add_up(&result));
}

#[test]
fn an_early_roth_earnings_withdrawal_bears_the_additional_tax_on_its_own_line() {
    let who = person("ann", (1980, 6, 15));
    let facts = json!({ "contribution_basis": 5_000.0 });
    let accounts = vec![account("roth", who.id, ROTH_IRA, "TaxFreeWrapper", 50_000.0, facts.clone())];
    let rules = rules(&plan(&household(&[who], Some("ca"), accounts, single())));
    let (id, owner, kind, pack) = ("roth".to_owned(), "ann".to_owned(), ROTH_IRA.to_owned(), PackData(facts));
    let alive = [owner.clone()];
    let state = rules.initial_state();
    let view = AccountView {
        id: &id,
        owner: &owner,
        kind: &kind,
        role: Role::TaxFreeWrapper,
        balance: 50_000.0,
        cost_basis: None,
        pack: &pack,
    };
    let parts = rules.characterise(&ctx(2026, &alive, &state), &view, 15_000.0);
    let early = Character::Other(EARLY_DISTRIBUTION.to_owned());
    assert!(parts.parts.iter().any(|(_, c, a)| *c == early && close(*a, 10_000.0)), "{:?}", parts.parts);
    let mut all = vec![("ann", Character::Earnings, 60_000.0)];
    all.extend(parts.parts.iter().map(|(_, c, a)| ("ann", c.clone(), *a)));
    let result = tax_2026(&rules, &["ann"], &income(&all));
    // §4.4: 5,000 of basis is not income; 10,000 of earnings is. AGI = 70,000; TI = 53,900;
    // §3.2: 5,800 + 22% × 3,500 = 6,570. §4.3 [S12 §72(t)(1)]: 10% × 10,000 = 1,000 more.
    let additional = line(&result, "Additional tax on early distributions").unwrap();
    assert!(close(additional.base, 10_000.0) && close(additional.amount, 1_000.0), "{additional:?}");
    assert!(close(result.total, 7_570.0), "{}", result.total);
    assert!(lines_add_up(&result));
    // The same income as plain pension income bears no additional tax.
    let plain = tax_2026(&rules, &["ann"], &income(&[("ann", Character::PensionTaxable, 70_000.0)]));
    assert!(close(result.total - plain.total, 1_000.0));
}

#[test]
fn the_survivor_files_single_from_the_year_after_the_death() {
    // Ann dies at 80, in March 2026; Ben, 76 in 2026, lives on. Figures held at 2026's (no
    // inflation), so 2027 uses the 2026 amounts; the seniors deduction runs to 2028 (§3.6).
    let people = [Who { life_expectancy: 80, ..person("ann", (1946, 3, 10)) }, person("ben", (1950, 7, 20))];
    let plan = plan(&household(&people, Some("ca"), Vec::new(), joint()));
    let rules = UsPack::new().rules(&plan, &figures(), &PriceLevel::Constant(0.0)).unwrap();
    let pension = income(&[("ben", Character::PensionTaxable, 60_000.0)]);
    let both = ["ann".to_owned(), "ben".to_owned()];
    let mut state: PackState = rules.initial_state();

    // The year of death is joint, and Ann, 65 at her death, counts (§2.2): 32,200 + 2 × 1,650 =
    // 35,500; seniors 2 × 6,000 (MAGI under $150,000). TI = 60,000 − 35,500 − 12,000 = 12,500.
    // §3.2 joint: 10% × 12,500 = 1,250.
    let year_of_death = rules.tax(&ctx(2026, &both, &state), &pension);
    assert!(close(year_of_death.total, 1_250.0), "{}", year_of_death.total);

    let changes = rules.on_death(&ctx(2026, &both, &state), &"ann".to_owned(), &[]);
    rules.apply(&mut state, &changes.effects);
    // 2027, single (§2.3): 16,100 + 2,050 = 18,150; seniors 6,000 (MAGI under $75,000).
    // TI = 60,000 − 18,150 − 6,000 = 35,850. §3.2 single: 1,240 + 12% × (35,850 − 12,400) = 4,054.
    let survivor = ["ben".to_owned()];
    let first_single = rules.tax(&ctx(2027, &survivor, &state), &pension);
    assert!(close(first_single.total, 4_054.0), "{}", first_single.total);
    assert!(first_single.lines.iter().all(|l| l.person.as_deref() == Some("ben")));
}

#[test]
fn a_joint_couple_with_one_spouse_over_65_gets_one_addition_and_one_seniors_deduction() {
    let rules = rules_for(&[person("ann", (1955, 4, 20)), person("ben", (1970, 11, 3))], joint());
    let result = tax_2026(&rules, &["ann", "ben"], &income(&[("ann", Character::PensionTaxable, 200_000.0)]));
    // §3.4: 32,200 + 1 × 1,650 = 33,850. §3.6: 1 × (6,000 − 6% × (200,000 − 150,000)) = 3,000.
    // TI = 200,000 − 33,850 − 3,000 = 163,150. §3.2: 11,600 + 22% × (163,150 − 100,800) = 11,600 + 13,717.
    assert!(close(result.total, 25_317.0), "{}", result.total);
    // §3.6: one qualified person, so the bracket rate × 1.06 = 23.32%.
    let margin = result.margins.get("ben").copied().unwrap();
    assert!((margin.marginal_rate - 0.22 * 1.06).abs() < 1e-6, "{margin:?}");
}

#[test]
fn a_spouse_who_dies_before_65_gets_no_addition_on_the_joint_return_for_the_year_of_death() {
    // Ann, born 1 January 1962, would count as 65 in 2026 (§1.2), but dies at 64 in January 2026,
    // so she doesn't (§2.2). Ben, 71, does.
    let people = [Who { life_expectancy: 64, ..person("ann", (1962, 1, 1)) }, person("ben", (1955, 4, 20))];
    let rules = rules_for(&people, joint());
    let result = tax_2026(&rules, &["ann", "ben"], &income(&[("ben", Character::PensionTaxable, 60_000.0)]));
    // §3.4: 32,200 + 1 × 1,650 = 33,850. §3.6: 1 × 6,000 (MAGI under $150,000).
    // TI = 60,000 − 33,850 − 6,000 = 20,150. §3.2 joint: 10% × 20,150 = 2,015.
    assert!(close(result.total, 2_015.0), "{}", result.total);
}

#[test]
fn someone_born_on_1_january_counts_as_65_a_year_early() {
    // §1.2: for 2026 the IRS states the test as "born before January 2, 1962" [S29 lines 42a–42b].
    let facts = |day: u8| PersonFacts {
        birth: Date { year: 1962, month: 1, day },
        retirement: YearMonth { year: 2027, month: 1 },
        age_59_half: None,
        death: None,
        government_pension: false,
        bailey_vested: false,
    };
    assert!(facts(1).counts_as_65(2026));
    assert!(!facts(2).counts_as_65(2026));
    assert!(facts(2).counts_as_65(2027));
}

#[test]
fn a_half_year_stub_halves_the_brackets_and_the_deduction() {
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    let alive = ["ann".to_owned()];
    let state = rules.initial_state();
    let stub = PeriodCtx { fraction: 0.5, ..ctx(2026, &alive, &state) };
    let result = rules.tax(&stub, &income(&[("ann", Character::PensionTaxable, 40_000.0)]));
    // §3.8 "Stub period": the 2026 single figures halved. Standard deduction 8,050; brackets 10% to
    // 6,200, 12% to 25,200, then 22%. TI = 40,000 − 8,050 = 31,950.
    // Tax = 10% × 6,200 + 12% × 19,000 + 22% × 6,750 = 620 + 2,280 + 1,485 = 4,385.
    assert!(close(result.total, 4_385.0), "{}", result.total);
}

#[test]
fn a_plan_that_starts_in_july_says_its_first_year_is_prorated() {
    let mut h = household(&[person("ann", (1980, 6, 15))], Some("ca"), Vec::new(), single());
    h.as_of = YearMonth { year: 2026, month: 7 };
    let warnings = rules(&plan(&h)).entitlement_streams().warnings;
    let stub = warnings.iter().find(|w| w.code == STUB_YEAR_PRORATED);
    assert!(stub.is_some_and(|w| w.data["fraction"] == 0.5), "{warnings:?}");
}

/// Returns to test the relations on: a young single filer with gains and interest, an older one
/// with dividends, and an older couple with gains, dividends and interest.
/// One person's income of one character.
type Part = (&'static str, Character, f64);

fn profiles() -> Vec<(UsRules, Vec<&'static str>, Vec<Part>)> {
    vec![
        (
            rules_for(&[person("ann", (1980, 6, 15))], single()),
            vec!["ann"],
            vec![("ann", Character::RealisedGain, 20_000.0), ("ann", Character::Interest, 5_000.0)],
        ),
        (
            rules_for(&[person("ann", (1955, 4, 20))], single()),
            vec!["ann"],
            vec![("ann", Character::Dividends, 40_000.0)],
        ),
        (
            rules_for(&[person("ann", (1955, 4, 20)), person("ben", (1960, 1, 1))], joint()),
            vec!["ann", "ben"],
            vec![
                ("ann", Character::RealisedGain, 60_000.0),
                ("ben", Character::Dividends, 30_000.0),
                ("ben", Character::Interest, 8_000.0),
            ],
        ),
    ]
}

fn with_pension(base: &[Part], pension: f64) -> IncomeBreakdown {
    let mut parts = base.to_vec();
    parts.push(("ann", Character::PensionTaxable, pension));
    income(&parts)
}

#[test]
fn tax_never_falls_as_ordinary_income_rises() {
    for (rules, alive, base) in profiles() {
        let mut last = 0.0;
        for step in 0..=900 {
            let pension = f64::from(step) * 997.0;
            let total = tax_2026(&rules, &alive, &with_pension(&base, pension)).total;
            assert!(total >= last - 1e-9, "pension {pension}: {total} < {last}");
            last = total;
        }
    }
}

#[test]
fn moving_a_dollar_from_ordinary_income_to_a_qualified_dividend_never_raises_tax_outside_one_window() {
    // §3.5: the zero-rate limit Z sits below the top of the 12% bracket (2026 single 49,450 against
    // 50,400). Where the ordinary part O lies between them, the moved dollar is taxed at 15% in
    // place of 12%, and the law itself charges 3 cents more. The NIIT can't add to it there: to
    // bind on investment income it needs more than $200,000 of other income (§3.7), and O is under
    // $50,400. Everywhere else the move never raises tax.
    let rules = rules_for(&[person("ann", (1980, 6, 15))], single());
    for gains in [0.0, 30_000.0, 150_000.0] {
        for step in 1..=700 {
            let ordinary = f64::from(step) * 1_009.0;
            let tax = |ordinary: f64, dividends: f64| {
                let parts = income(&[
                    ("ann", Character::PensionTaxable, ordinary),
                    ("ann", Character::Dividends, dividends),
                    ("ann", Character::RealisedGain, gains),
                ]);
                tax_2026(&rules, &["ann"], &parts).total
            };
            let before = tax(ordinary, 1_000.0);
            let after = tax(ordinary - 1.0, 1_001.0);
            let taxable = ordinary + 1_000.0 + gains - 16_100.0;
            let o = taxable - 1_000.0 - gains;
            let in_window = o > 49_450.0 - 1.0 && o <= 50_400.0;
            let allowed = if in_window { 0.03 + 1e-9 } else { 1e-9 };
            assert!(after - before <= allowed, "ordinary {ordinary}, gains {gains}: {before} → {after}");
        }
    }
}

#[test]
fn margins_match_the_tax_and_change_exactly_at_the_next_threshold() {
    // docs/07 §6.2: the marginal rate is the finite difference of the tax for a small rise in
    // pension income, and adding `next_threshold` changes it while slightly less doesn't.
    for (rules, alive, base) in profiles() {
        for step in 0..=120 {
            let pension = f64::from(step) * 6_143.0;
            let result = tax_2026(&rules, &alive, &with_pension(&base, pension));
            let margin = result.margins.get("ann").copied().unwrap();
            let rate_at = |extra: f64| {
                let a = tax_2026(&rules, &alive, &with_pension(&base, pension + extra)).total;
                let b = tax_2026(&rules, &alive, &with_pension(&base, pension + extra + 0.01)).total;
                (b - a) / 0.01
            };
            if margin.next_threshold.is_none_or(|t| t > 0.02) {
                assert!((rate_at(0.0) - margin.marginal_rate).abs() < 1e-4, "pension {pension}: {margin:?}");
            }
            if let Some(t) = margin.next_threshold {
                if t > 0.05 {
                    assert!((rate_at(t - 0.05) - margin.marginal_rate).abs() < 1e-4, "pension {pension}: {margin:?}");
                }
                assert!((rate_at(t) - margin.marginal_rate).abs() > 1e-4, "pension {pension}: {margin:?}");
            }
        }
    }
}
