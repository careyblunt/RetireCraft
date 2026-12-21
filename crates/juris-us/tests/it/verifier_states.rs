//! The US Verifier's state cases (#84 part 2; docs/07 §16.2, R21): one household at a typical
//! retiree income in each modelled state with an income tax, Washington's capital gains tax, and
//! two states with none.
//!
//! Every expected value was worked out by the Verifier from the state's own publication, read on
//! 2026-12-21, by arithmetic on its figures; the arithmetic is also in the Verifier's script in
//! `docs/verifier/us-2026.md`. The state tax is the difference between the tax in the state and in
//! Texas, which has none (us.md §17.3), so the federal part cancels. Every person here is 62 or
//! over, so no withdrawal is early.

use std::collections::BTreeMap;

use retirecraft_core::model::account::Role;
use retirecraft_core::{
    AccountView, Character, ContributionRequest, IncomeBreakdown, PackData, PeriodCtx, Rules, TaxResult, YearMonth,
};
use retirecraft_juris_us::UsRules;
use retirecraft_juris_us::kinds::TRAD_401K;
use serde_json::{Value, json};

use crate::support::{Who, account, ctx, household, joint, person, plan, rules, single};

fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in parts {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

fn rules_for(people: &[Who], status: Value) -> UsRules {
    let people: Vec<Who> = people.iter().map(|w| Who { ..*w }).collect();
    rules(&plan(&household(&people, Some("tx"), Vec::new(), status)))
}

fn tax_in(r: &UsRules, region: &str, alive: &[&str], parts: &IncomeBreakdown) -> TaxResult {
    let alive: Vec<String> = alive.iter().map(|s| (*s).to_owned()).collect();
    let state = r.initial_state();
    r.tax(&PeriodCtx { region: Some(region), ..ctx(2026, &alive, &state) }, parts)
}

/// What `region` adds to the federal tax for 2026 on the same income.
fn state_tax(r: &UsRules, region: &str, alive: &[&str], parts: &IncomeBreakdown) -> f64 {
    tax_in(r, region, alive, parts).total - tax_in(r, "tx", alive, parts).total
}

/// A couple both born in 1960, so 66 in 2026: over 62 and 65 everywhere, and past 59½.
fn couple_66() -> UsRules {
    rules_for(&[person("a", (1960, 5, 10)), person("b", (1960, 8, 20))], joint())
}

#[test]
fn california_s_own_worked_example_less_the_joint_exemption_credit() {
    // FTB, 2026 California Tax Rate Schedules, "How to Figure Tax": a joint return with taxable
    // income $125,000 is $4,109.92 + 8% × ($125,000 − $118,996) = $4,590.24 (Schedule Y). FTB Tax
    // News, 2026 Indexing: standard deduction $11,800 joint; personal exemption credit $316 joint.
    // A couple under 65 with $136,800 of wages has taxable income $136,800 − $11,800 = $125,000,
    // and AGI far below the credit's phase-out, so CA tax = $4,590.24 − $316 = $4,274.24.
    let r = rules_for(&[person("a", (1975, 3, 1)), person("b", (1976, 7, 1))], joint());
    let parts = income(&[("a", Character::Earnings, 136_800.0)]);
    let tax = state_tax(&r, "ca", &["a", "b"], &parts);
    assert!(close(tax, 4_274.24), "{tax}");
}

#[test]
fn california_leaves_social_security_out_and_taxes_a_pension_on_schedule_x() {
    // Single, 64 (no senior credit): an IRA withdrawal of $60,000 and $20,000 of Social Security.
    // FTB: Social Security is not taxed (Schedule CA line 6); the withdrawal is. Taxable income
    // $60,000 − $5,900 = $54,100. Schedule X: $1,056.74 + 6% × ($54,100 − $42,861) = $1,731.08;
    // less the $158 personal exemption credit: $1,573.08.
    let r = rules_for(&[person("a", (1962, 4, 4))], single());
    let parts = income(&[("a", Character::PensionTaxable, 60_000.0), ("a", Character::StatePension, 20_000.0)]);
    let tax = state_tax(&r, "ca", &["a"], &parts);
    assert!(close(tax, 1_573.08), "{tax}");
}

#[test]
fn california_taxes_gains_as_ordinary_income() {
    // Joint, under 65: wages $300,000 and a $100,000 long-term gain. FTB: "No special rate for long
    // term capital gains exists". Taxable income $400,000 − $11,800 = $388,200. Schedule Y:
    // $6,621.76 + 9.3% × ($388,200 − $150,394) = $28,737.718; less $316: $28,421.72. Below $1M,
    // so no Behavioral Health Services Tax.
    let r = rules_for(&[person("a", (1975, 3, 1)), person("b", (1976, 7, 1))], joint());
    let parts = income(&[("a", Character::Earnings, 300_000.0), ("b", Character::RealisedGain, 100_000.0)]);
    let tax = state_tax(&r, "ca", &["a", "b"], &parts);
    assert!(close(tax, 28_421.72), "{tax}");
}

#[test]
fn new_york_excludes_20_000_of_each_spouse_s_ira_withdrawals_and_their_social_security() {
    // Joint, both 66: IRA withdrawals of $60,000 each and $50,000 of Social Security (federal AGI
    // includes some of it). Tax Law §612(c)(3-c): taxable Social Security is subtracted; §612(c)(3-a):
    // up to $20,000 each of IRA distributions after 59½. NY AGI = $120,000 − $40,000 = $80,000,
    // under $107,650, so no supplemental tax (§601(d-5)). Taxable income $80,000 − $16,050 =
    // $63,950. §601(a)(1)(B)(vii): $1,174 + 5.4% × ($63,950 − $27,900) = $3,120.70.
    let r = couple_66();
    let parts = income(&[
        ("a", Character::PensionTaxable, 60_000.0),
        ("b", Character::PensionTaxable, 60_000.0),
        ("a", Character::StatePension, 30_000.0),
        ("b", Character::StatePension, 20_000.0),
    ]);
    let tax = state_tax(&r, "ny", &["a", "b"], &parts);
    assert!(close(tax, 3_120.70), "{tax}");
}

#[test]
fn pennsylvania_taxes_interest_and_dividends_but_not_a_retiree_s_ira_or_social_security() {
    // Joint, both 66: an IRA withdrawal of $50,000, interest $5,000, dividends $10,000 and Social
    // Security $30,000. PA Personal Income Tax Guide: an IRA distribution is not taxed when no
    // early-withdrawal penalty applies, and Social Security is not taxable; interest and dividends
    // are their own classes. Act 2 of 1971 §302: 3.07% × $15,000 = $460.50. No standard deduction.
    let r = couple_66();
    let parts = income(&[
        ("a", Character::PensionTaxable, 50_000.0),
        ("a", Character::Interest, 5_000.0),
        ("b", Character::Dividends, 10_000.0),
        ("b", Character::StatePension, 30_000.0),
    ]);
    let tax = state_tax(&r, "pa", &["a", "b"], &parts);
    assert!(close(tax, 460.50), "{tax}");
}

#[test]
fn pennsylvania_taxes_wages_before_the_401k_deferral() {
    // Single, 63, still working: wages $90,000, of which $10,000 is deferred into a traditional
    // 401(k). PA Personal Income Tax Guide (Gross Compensation): employee contributions to a
    // 401(k) are taxable compensation when made, so PA taxes the whole $90,000: 3.07% × $90,000 =
    // $2,763. Federally the deferral is off income; the difference with Texas holds the state alone.
    let accts = vec![account("k", "a", TRAD_401K, "PreTaxPension", 0.0, json!({}))];
    let people = [Who { retires: (2030, 1), ..person("a", (1963, 2, 2)) }];
    let r = rules(&plan(&household(&people, Some("tx"), accts, single())));
    let alive = vec!["a".to_owned()];
    let parts = income(&[("a", Character::Earnings, 90_000.0)]);
    let mut state = r.initial_state();
    let (id, owner, kind, pack) = ("k".to_owned(), "a".to_owned(), TRAD_401K.to_owned(), PackData(json!({})));
    let view = AccountView {
        id: &id,
        owner: &owner,
        kind: &kind,
        role: Role::PreTaxPension,
        balance: 0.0,
        cost_basis: None,
        pack: &pack,
    };
    let months = (YearMonth { year: 2026, month: 1 }, YearMonth { year: 2026, month: 12 });
    let req = ContributionRequest { account: id.clone(), employee: 10_000.0, employer: 0.0, months };
    let out = r.contribute(&ctx(2026, &alive, &state), &parts, &[view], &[req]);
    assert!(out[0].refused.abs() < 1e-9, "{:?}", out[0]);
    r.apply(&mut state, &out[0].effects);
    let in_pa = r.tax(&PeriodCtx { region: Some("pa"), ..ctx(2026, &alive, &state) }, &parts);
    let in_tx = r.tax(&ctx(2026, &alive, &state), &parts);
    assert!(
        in_tx.lines.iter().any(|l| l.label_key == "Pre-tax contributions taken off income"
            && close(l.amount.abs().max(l.base.abs()), 10_000.0)),
        "{:?}",
        in_tx.lines
    );
    let tax = in_pa.total - in_tx.total;
    assert!(close(tax, 2_763.0), "{tax}");
}

#[test]
fn illinois_subtracts_retirement_income_and_gives_each_person_over_65_another_1000() {
    // Joint, both 66: IRA withdrawals $80,000, Social Security $40,000, interest $10,000. IL-1040
    // instructions line 5 and Pub. 120: retirement income and taxable Social Security are
    // subtracted, so the base is the interest, $10,000. Exemptions: $2,925 each for 2026 (IL
    // Q&A 851) and $1,000 each for 65 or over: $7,850. 4.95% × ($10,000 − $7,850) = $106.425.
    let r = couple_66();
    let parts = income(&[
        ("a", Character::PensionTaxable, 80_000.0),
        ("a", Character::StatePension, 25_000.0),
        ("b", Character::StatePension, 15_000.0),
        ("b", Character::Interest, 10_000.0),
    ]);
    let tax = state_tax(&r, "il", &["a", "b"], &parts);
    assert!(close(tax, 106.425), "{tax}");
}

#[test]
fn georgia_s_retirement_exclusion_is_per_person_and_capped_at_65_000_over_65() {
    // Joint, both 66: a's IRA withdrawals $120,000, b's $30,000, Social Security $40,000. Georgia
    // DOR (2026 updates): 4.99% and a standard deduction of $30,000 joint. Retirement income
    // exclusion at 65 or over $65,000 a person, each on their own income: a $65,000, b $30,000.
    // Social Security is subtracted. Taxable $150,000 − $95,000 − $30,000 = $25,000; × 4.99% =
    // $1,247.50.
    let r = couple_66();
    let parts = income(&[
        ("a", Character::PensionTaxable, 120_000.0),
        ("b", Character::PensionTaxable, 30_000.0),
        ("a", Character::StatePension, 24_000.0),
        ("b", Character::StatePension, 16_000.0),
    ]);
    let tax = state_tax(&r, "ga", &["a", "b"], &parts);
    assert!(close(tax, 1_247.50), "{tax}");
}

#[test]
fn north_carolina_taxes_an_ira_at_3_99_percent_after_its_standard_deduction() {
    // Joint, both 66: IRA withdrawals $100,000 and Social Security $40,000. NC DOR: 3.99% for 2026;
    // standard deduction $25,500 joint, no addition for age; taxable Social Security deducted
    // (Schedule S line 19). ($100,000 − $25,500) × 3.99% = $2,972.55.
    let r = couple_66();
    let parts = income(&[("a", Character::PensionTaxable, 100_000.0), ("b", Character::StatePension, 40_000.0)]);
    let tax = state_tax(&r, "nc", &["a", "b"], &parts);
    assert!(close(tax, 2_972.55), "{tax}");
}

#[test]
fn new_jersey_s_pension_exclusion_falls_to_25_percent_between_125_000_and_150_000() {
    // Joint, both 66: a's IRA withdrawals $100,000, b's wages $20,000, interest $10,000. NJ-1040
    // instructions: total income $130,000 (Social Security would be exempt). Pension exclusion
    // (line 28a) for total income $125,001–$150,000 joint: 25% of the qualifying pension income,
    // $25,000. Wages over $3,000, so no other retirement income exclusion (line 28b). Gross income
    // $105,000, above the $20,000 filing threshold. Exemptions $1,000 each and $1,000 each at 65:
    // $4,000. Taxable $101,000. Joint schedule, $80,000–$150,000: × 5.525% − $2,775 = $2,805.25.
    let r = couple_66();
    let parts = income(&[
        ("a", Character::PensionTaxable, 100_000.0),
        ("b", Character::Earnings, 20_000.0),
        ("b", Character::Interest, 10_000.0),
    ]);
    let tax = state_tax(&r, "nj", &["a", "b"], &parts);
    assert!(close(tax, 2_805.25), "{tax}");
}

#[test]
fn virginia_gives_each_spouse_over_65_the_age_deduction_below_75_000() {
    // Joint, both born 1960 (on or before 1 January 1962, and 65 by the age date): a's IRA
    // withdrawals $70,000, b's Social Security $40,000. Code of Virginia §58.1-322.02(3): taxable
    // Social Security is subtracted, so X = $70,000. §58.1-322.03(5): $12,000 each, reduced by the
    // excess of X over $75,000 (none): $24,000. VAGI $46,000. §58.1-322.03: standard deduction
    // $17,500 joint, exemptions $930 each and $800 each at 65: $3,460. T = $25,040. 760ES schedule:
    // $720 + 5.75% × ($25,040 − $17,000) = $1,182.30. b's own VAGI is nil, so no spouse tax
    // adjustment.
    let r = couple_66();
    let parts = income(&[("a", Character::PensionTaxable, 70_000.0), ("b", Character::StatePension, 40_000.0)]);
    let tax = state_tax(&r, "va", &["a", "b"], &parts);
    assert!(close(tax, 1_182.30), "{tax}");
}

#[test]
fn washington_taxes_a_long_term_gain_over_its_290_000_deduction_at_7_percent() {
    // Single: a $400,000 long-term gain from a taxable account. RCW 82.87.040: 7%, plus 2.9% over
    // $1,000,000; WA DOR: the 2026 standard deduction is $290,000. 7% × $110,000 = $7,700.
    let r = rules_for(&[person("a", (1970, 1, 15))], single());
    let parts = income(&[("a", Character::RealisedGain, 400_000.0)]);
    let tax = state_tax(&r, "wa", &["a"], &parts);
    assert!(close(tax, 7_700.0), "{tax}");
}

#[test]
fn florida_and_nevada_add_nothing_to_a_retiree_s_tax() {
    // Florida DOR and Nevada DOT: no personal income tax.
    let r = couple_66();
    let parts = income(&[
        ("a", Character::PensionTaxable, 90_000.0),
        ("b", Character::Dividends, 20_000.0),
        ("b", Character::StatePension, 30_000.0),
    ]);
    for region in ["fl", "nv"] {
        let tax = state_tax(&r, region, &["a", "b"], &parts);
        assert!(tax.abs() < 1e-9, "{region}: {tax}");
    }
}
