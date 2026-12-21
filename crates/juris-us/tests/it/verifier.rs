//! The US Verifier's cases (#84; docs/07 §16.2, R21).
//!
//! Every expected value here was worked out by the Verifier, apart from the implementation, from a
//! published source or from arithmetic on cited figures. Each test names its source, the figures
//! and the arithmetic. The arithmetic was also run in a script of the Verifier's own, kept with the
//! report in `docs/verifier/us-2026.md`. Sources were read on 2026-12-21.
//!
//! Figures for 2026, read in the sources themselves:
//! - Rev. Proc. 2025-32 §4.01 Tables 1 and 3 (the rate schedules), §4.03 (maximum zero rate amounts
//!   $98,900 joint and $49,450 single; maximum 15% rate amounts $613,700 and $545,500), §4.14
//!   (standard deduction $32,200 joint and $16,100 single; addition for age $1,650 married, $2,050
//!   unmarried).
//! - 26 U.S.C. §151(d)(5)(C) ($6,000 for each qualified individual, less 6% of MAGI over $75,000, or
//!   $150,000 joint); §1411 (3.8% over $200,000, or $250,000 joint); §86(c) (base amounts $25,000
//!   and $32,000, adjusted base amounts $34,000 and $44,000).
//! - Notice 2025-67 (the plan and IRA limits) and Rev. Proc. 2025-19 §2.01 (the HSA limits).

use std::collections::BTreeMap;

use retirecraft_core::model::account::{EmployerRule, Role};
use retirecraft_core::model::household::Household;
use retirecraft_core::model::stream::{CashFlowStream, StreamBoundary};
use retirecraft_core::{
    Access, AccountView, Character, ContributionRequest, ContributionResult, Date, IncomeBreakdown, IncomeParts,
    PackData, PackState, Rules, TaxResult, YearMonth,
};
use retirecraft_juris_us::UsRules;
use retirecraft_juris_us::kinds::{HSA, ROTH_IRA, SIMPLE_IRA, TRAD_401K, TRAD_IRA};
use retirecraft_juris_us::rules::EARLY_DISTRIBUTION;
use retirecraft_juris_us::social_security::{claim_factor, survivor_factor, widow_benefit};
use serde_json::{Value, json};

use crate::support::{Who, account, ctx, household, joint, person, plan, rules, single};

// ---- Helpers ------------------------------------------------------------------------------------

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

fn ids(who: &[&str]) -> Vec<String> {
    who.iter().map(|s| (*s).to_owned()).collect()
}

fn income(parts: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in parts {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

/// The rules for a household of `people` with no accounts, filing with `status`, in Texas (no
/// state tax on wages or retirement income, us.md §17.3), so the federal tax stands alone.
fn rules_for(people: &[Who], status: Value) -> UsRules {
    let people: Vec<Who> = people.iter().map(|w| Who { ..*w }).collect();
    rules(&plan(&household(&people, Some("tx"), Vec::new(), status)))
}

/// The tax for 2026 of `alive` on `parts`, with the pack's state as it starts.
fn tax_2026(r: &UsRules, alive: &[&str], parts: &IncomeBreakdown) -> TaxResult {
    let alive = ids(alive);
    let state = r.initial_state();
    r.tax(&ctx(2026, &alive, &state), parts)
}

fn line(result: &TaxResult, label: &str) -> Option<(f64, f64)> {
    result.lines.iter().find(|l| l.label_key == label).map(|l| (l.base, l.amount))
}

// ---- Federal: the rate schedules (Rev. Proc. 2025-32 §4.01) -------------------------------------

#[test]
fn each_band_s_base_tax_is_what_the_bands_below_it_produce() {
    // Rev. Proc. 2025-32 §4.01 Table 1 (joint) and Table 3 (single), each "over" limit with its
    // base tax, as printed. The script checks each base against the lower bands' limits and rates
    // (for example joint 22%: $2,480 + 12% × ($100,800 − $24,800) = $11,600), and all agree. Here
    // the pack is asked the tax on taxable income equal to each limit: it must be the base.
    // Under 65, no other income, so taxable income = income − the standard deduction (§4.14).
    let joint_bands = [
        (24_800.0, 2_480.0),
        (100_800.0, 11_600.0),
        (211_400.0, 35_932.0),
        (403_550.0, 82_048.0),
        (512_450.0, 116_896.0),
        (768_700.0, 206_583.50),
    ];
    let single_bands = [
        (12_400.0, 1_240.0),
        (50_400.0, 5_800.0),
        (105_700.0, 17_966.0),
        (201_775.0, 41_024.0),
        (256_225.0, 58_448.0),
        (640_600.0, 192_979.25),
    ];
    let couple = rules_for(&[person("a", (1980, 6, 15)), person("b", (1980, 6, 15))], joint());
    for (over, base) in joint_bands {
        let total = tax_2026(&couple, &["a", "b"], &income(&[("a", Character::PensionTaxable, over + 32_200.0)])).total;
        assert!(close(total, base), "joint at {over}: {total}, not {base}");
    }
    let alone = rules_for(&[person("a", (1980, 6, 15))], single());
    for (over, base) in single_bands {
        let total = tax_2026(&alone, &["a"], &income(&[("a", Character::PensionTaxable, over + 16_100.0)])).total;
        assert!(close(total, base), "single at {over}: {total}, not {base}");
    }
}

#[test]
fn the_top_bands_tax_37_percent_over_their_limits() {
    // Rev. Proc. 2025-32 Table 3: single taxable income $700,000 is $192,979.25 + 37% × ($700,000 −
    // $640,600) = $192,979.25 + $21,978 = $214,957.25. Table 1: joint $800,000 is $206,583.50 + 37%
    // × $31,300 = $218,164.50. Under 65, so the income is the taxable income plus $16,100 or $32,200.
    let alone = rules_for(&[person("a", (1980, 6, 15))], single());
    let total = tax_2026(&alone, &["a"], &income(&[("a", Character::Earnings, 716_100.0)])).total;
    assert!(close(total, 214_957.25), "{total}");
    let couple = rules_for(&[person("a", (1980, 6, 15)), person("b", (1982, 1, 9))], joint());
    let total = tax_2026(&couple, &["a", "b"], &income(&[("b", Character::Earnings, 832_200.0)])).total;
    assert!(close(total, 218_164.50), "{total}");
}

// ---- Federal: gains and qualified dividends (26 U.S.C. §1(h); the 1040 worksheet) -----------------

#[test]
fn gains_past_the_15_percent_limit_are_taxed_at_20_percent_with_the_niit() {
    // Single, under 65: $400,000 of wages and $300,000 of long-term gain. AGI $700,000; taxable
    // income $683,900. Qualified Dividends and Capital Gain Tax Worksheet (Instructions for Form
    // 1040, line 16): ordinary part O = $383,900; Z = $49,450 is below O, so nothing at 0%; the 15%
    // part runs from $383,900 to F = $545,500, $161,600; the 20% part is the rest, $138,400.
    // T(O) = $58,448 + 35% × ($383,900 − $256,225) = $103,134.25. Worksheet: $103,134.25 + 15% ×
    // $161,600 + 20% × $138,400 = $103,134.25 + $24,240 + $27,680 = $155,054.25, below the tax on
    // all $683,900 by the schedule ($206,322.25), so it stands.
    // NIIT (§1411): the lesser of NII $300,000 and MAGI over $200,000 ($500,000), × 3.8% = $11,400.
    let alone = rules_for(&[person("a", (1980, 6, 15))], single());
    let parts = income(&[("a", Character::Earnings, 400_000.0), ("a", Character::RealisedGain, 300_000.0)]);
    let result = tax_2026(&alone, &["a"], &parts);
    assert!(close(result.total, 155_054.25 + 11_400.0), "{}", result.total);
    assert!(
        line(&result, "Federal tax on gains and qualified dividends at 20%").is_some_and(|(b, _)| close(b, 138_400.0))
    );
    assert!(line(&result, "Net investment income tax").is_some_and(|(_, a)| close(a, 11_400.0)));
}

#[test]
fn a_dollar_moved_to_a_qualified_dividend_costs_three_cents_only_between_z_and_the_top_of_12_percent() {
    // #84 comment from #80: confirm the window. With the worksheet's lines 21–25 (us.md §3.5 step 7),
    // once the worksheet is below the schedule, a dollar taken from ordinary income and paid as a
    // qualified dividend changes the tax by −(ordinary rate) + (gains rate at the top of the stack).
    // Single, under 65, with $10,000 of dividends already:
    // - Wages $66,000: TI $59,900, O = $49,900, above Z = $49,450 and below the 12% limit $50,400.
    //   Worksheet T(49,900) + 15% × 10,000 = 5,740 + 1,500 = $7,240, below T(59,900) = $7,890.
    //   Moving $1: T(49,899) = 5,739.88; + 15% × 10,001 = 1,500.15; $7,240.03. Up 3 cents (−12 + 15).
    // - Wages $64,000: O = $47,900, below Z: the freed dollar of zero band moves a dollar of
    //   dividend from 15% to 0%: −12 cents.
    // - Wages $67,500: O = $51,400, in the 22% band: −22 + 15 = −7 cents.
    // The joint window is $98,900 to $100,800: wages $132,000 and dividends $20,000 (O = $99,800),
    // up 3 cents too. No NIIT arises (MAGI below the thresholds).
    let shift = |r: &UsRules, who: &[&str], wages: f64, dividends: f64| {
        let at = |w: f64, d: f64| {
            tax_2026(r, who, &income(&[("a", Character::Earnings, w), ("a", Character::Dividends, d)])).total
        };
        at(wages - 1.0, dividends + 1.0) - at(wages, dividends)
    };
    let alone = rules_for(&[person("a", (1980, 6, 15))], single());
    assert!((shift(&alone, &["a"], 66_000.0, 10_000.0) - 0.03).abs() < 1e-6);
    assert!((shift(&alone, &["a"], 64_000.0, 10_000.0) + 0.12).abs() < 1e-6);
    assert!((shift(&alone, &["a"], 67_500.0, 10_000.0) + 0.07).abs() < 1e-6);
    let couple = rules_for(&[person("a", (1980, 6, 15)), person("b", (1980, 6, 15))], joint());
    assert!((shift(&couple, &["a", "b"], 132_000.0, 20_000.0) - 0.03).abs() < 1e-6);
}

// ---- Federal: the senior deduction and the NIIT -------------------------------------------------

#[test]
fn a_joint_return_with_both_spouses_over_65_phases_each_senior_deduction_by_6_percent() {
    // 26 U.S.C. §151(d)(5)(C); Schedule 1-A (2026) lines 37–43. Joint, MAGI $220,000; a was born in
    // 1958 and b in 1959 (both 65 or over), each a qualified individual. Two additions for age:
    // $32,200 + 2 × $1,650 = $35,500. Each $6,000 is reduced by 6% of MAGI over $150,000, $4,200,
    // leaving $1,800 each: $3,600. TI = $220,000 − $35,500 − $3,600 = $180,900; tax $11,600 + 22% ×
    // ($180,900 − $100,800) = $11,600 + $17,622 = $29,222. In the phase-out a dollar of MAGI
    // takes 6 cents off each deduction, so it costs 22% × 1.12 = 24.64%.
    let couple = rules_for(&[person("a", (1958, 3, 1)), person("b", (1959, 9, 9))], joint());
    let result = tax_2026(&couple, &["a", "b"], &income(&[("b", Character::PensionTaxable, 220_000.0)]));
    assert!(close(result.total, 29_222.0), "{}", result.total);
    assert!(line(&result, "Federal deduction for seniors").is_some_and(|(b, _)| close(b, 3_600.0)));
    let margin = result.margins.get("a").map(|m| m.marginal_rate).unwrap_or(0.0);
    assert!((margin - 0.22 * 1.12).abs() < 1e-6, "{margin}");
}

#[test]
fn the_senior_deduction_is_gone_at_175_000_single() {
    // §151(d)(5)(C)(iii): $6,000 − 6% × ($175,000 − $75,000) = 0. Single, born 1955: SD $16,100 +
    // $2,050 = $18,150. TI $156,850; tax $17,966 + 24% × ($156,850 − $105,700) = $30,242.
    let alone = rules_for(&[person("a", (1955, 4, 20))], single());
    let result = tax_2026(&alone, &["a"], &income(&[("a", Character::PensionTaxable, 175_000.0)]));
    assert!(close(result.total, 30_242.0), "{}", result.total);
    assert!(line(&result, "Federal deduction for seniors").is_none_or(|(b, _)| close(b, 0.0)));
}

#[test]
fn a_joint_niit_falls_on_the_lesser_of_dividends_and_magi_over_250_000() {
    // §1411(a)(1), (b): joint, under 65, wages $260,000 and qualified dividends $40,000. MAGI
    // $300,000; over the threshold by $50,000; NII $40,000: NIIT 3.8% × $40,000 = $1,520.
    // TI $267,800, O = $227,800: T(O) = $35,932 + 24% × $16,400 = $39,868; the dividends sit at
    // $227,800–$267,800, all at 15% (Z = $98,900, F = $613,700): $6,000. Regular $45,868.
    let couple = rules_for(&[person("a", (1980, 6, 15)), person("b", (1980, 6, 15))], joint());
    let parts = income(&[("a", Character::Earnings, 260_000.0), ("b", Character::Dividends, 40_000.0)]);
    let result = tax_2026(&couple, &["a", "b"], &parts);
    assert!(close(result.total, 45_868.0 + 1_520.0), "{}", result.total);
    assert!(line(&result, "Net investment income tax").is_some_and(|(b, a)| close(b, 40_000.0) && close(a, 1_520.0)));
}

#[test]
#[ignore = "pack defect #578"]
fn the_capital_loss_allowed_against_income_also_reduces_net_investment_income() {
    // 26 CFR 1.1411-4(d)(2): "Losses allowable under section 1211(b) are permitted to offset gain
    // from the disposition of assets other than capital assets", and §1.1411-4(d)(3)(ii) Example 1,
    // Year 1: single, wages $300,000, interest $5,000, net capital loss $30,000. "A may reduce net
    // investment income by the $3,000 of the excess of capital losses over capital gains allowed for
    // income tax purposes under section 1211(b)." Form 8960 line 5a likewise takes the net gain or
    // loss from Form 1040 line 7a. So NII = $5,000 − $3,000 = $2,000.
    // AGI = $305,000 − $3,000 = $302,000; over $200,000 by $102,000: NIIT 3.8% × $2,000 = $76.
    // TI $285,900: $58,448 + 35% × $29,675 = $68,834.25.
    let alone = rules_for(&[person("a", (1980, 6, 15))], single());
    let parts = income(&[
        ("a", Character::Earnings, 300_000.0),
        ("a", Character::Interest, 5_000.0),
        ("a", Character::RealisedGain, -30_000.0),
    ]);
    let result = tax_2026(&alone, &["a"], &parts);
    let niit = line(&result, "Net investment income tax").map_or(0.0, |(_, a)| a);
    assert!(close(niit, 76.0), "NIIT {niit}, not $76 (3.8% of $2,000)");
    assert!(close(result.total, 68_834.25 + 76.0), "{}", result.total);
}

#[test]
fn a_loss_carried_forward_reduces_the_next_year_s_net_gain_for_the_niit() {
    // 26 CFR 1.1411-4(d)(3)(ii) Example 1, Year 2: a $30,000 gain, less the $27,000 carried from
    // Year 1 (§1212(b)), is $3,000 of net gain for §1411. The same wages and interest: NII $5,000 +
    // $3,000 = $8,000, well under MAGI over $200,000, so NIIT = 3.8% × $8,000 = $304. §1411's
    // threshold is not indexed, so the indexed 2027 figures don't change it.
    let alone = rules_for(&[person("a", (1980, 6, 15))], single());
    let who = ids(&["a"]);
    let mut state = alone.initial_state();
    let year_one = income(&[
        ("a", Character::Earnings, 300_000.0),
        ("a", Character::Interest, 5_000.0),
        ("a", Character::RealisedGain, -30_000.0),
    ]);
    let effects = alone.end_period(&ctx(2026, &who, &state), &[], &year_one).effects;
    alone.apply(&mut state, &effects);
    let year_two = income(&[
        ("a", Character::Earnings, 300_000.0),
        ("a", Character::Interest, 5_000.0),
        ("a", Character::RealisedGain, 30_000.0),
    ]);
    let result = alone.tax(&ctx(2027, &who, &state), &year_two);
    let niit = line(&result, "Net investment income tax").map_or(0.0, |(_, a)| a);
    assert!(close(niit, 304.0), "{niit}");
}

// ---- Federal: Social Security benefits (26 U.S.C. §86; Pub. 915 (2026)) -------------------------

#[test]
fn pub_915_example_3_taxes_6275_of_10000_on_a_joint_return() {
    // IRS Publication 915 (2026), Example 3 and its filled-in Worksheet 1: joint; benefits $10,000
    // (the example's are the SSEB portion of railroad tier 1 benefits, Form RRB-1099 box 5, which
    // §86 taxes as Social Security; entered here as Social Security);
    // a pension of $38,000 and $2,500 of interest on line 3 ($2,300 taxable plus $200 of savings
    // bond interest excluded on Form 8815, which the worksheet adds back). Line 6 $45,500 over
    // $32,000 is $13,500; the $12,000 tier leaves $1,500; 50% of $12,000 is $6,000, capped at line 2
    // ($5,000); + 85% × $1,500 = $1,275; $6,275, under 85% of the benefits ($8,500).
    // The model has no savings bond exclusion, so the $2,500 is entered as interest: the worksheet's
    // line 3 is the same, and so is the taxable amount. Both under 65 (chosen): AGI $40,500 + $6,275
    // = $46,775; TI $14,575; tax 10% = $1,457.50.
    let couple = rules_for(&[person("a", (1962, 6, 15)), person("b", (1963, 2, 9))], joint());
    let parts = income(&[
        ("a", Character::StatePension, 10_000.0),
        ("b", Character::PensionTaxable, 38_000.0),
        ("b", Character::Interest, 2_500.0),
    ]);
    let result = tax_2026(&couple, &["a", "b"], &parts);
    assert!(line(&result, "Taxable part of Social Security benefits").is_some_and(|(b, _)| close(b, 6_275.0)));
    assert!(close(result.total, 1_457.50), "{}", result.total);
}

#[test]
fn pub_915_example_2_taxes_none_once_the_ira_deduction_is_taken() {
    // Pub. 915 (2026) Example 2: joint; Casey's benefits $5,600 and pension $15,500; Pat's wages
    // $14,000 and a deductible $1,000 IRA contribution (no plan at work); $250 of interest. Line 3
    // $29,750; line 6 $32,550; less the $1,000 deduction (line 7) is $31,550, not over $32,000, so
    // none is taxable. Without the deduction it would be ($32,550 − $32,000) / 2 = $275.
    let accts = vec![account("ira", "pat", TRAD_IRA, "PreTaxPension", 0.0, json!({}))];
    let people = [person("casey", (1959, 6, 15)), Who { retires: (2040, 1), ..person("pat", (1972, 2, 9)) }];
    let r = rules(&plan(&household(&people, Some("tx"), accts, joint())));
    let alive = ids(&["casey", "pat"]);
    let parts = income(&[
        ("casey", Character::StatePension, 5_600.0),
        ("casey", Character::PensionTaxable, 15_500.0),
        ("pat", Character::Earnings, 14_000.0),
        ("pat", Character::Interest, 250.0),
    ]);
    let mut state = r.initial_state();
    let without = r.tax(&ctx(2026, &alive, &state), &parts);
    assert!(line(&without, "Taxable part of Social Security benefits").is_some_and(|(b, _)| close(b, 275.0)));
    let (id, owner, kind, pack) = ("ira".to_owned(), "pat".to_owned(), TRAD_IRA.to_owned(), PackData(json!({})));
    let view = AccountView {
        id: &id,
        owner: &owner,
        kind: &kind,
        role: Role::PreTaxPension,
        balance: 0.0,
        cost_basis: None,
        pack: &pack,
    };
    let req = ContributionRequest { account: id.clone(), employee: 1_000.0, employer: 0.0, months: year(2026) };
    let out = r.contribute(&ctx(2026, &alive, &state), &parts, &[view], &[req]);
    assert!(close(out[0].refused, 0.0), "{:?}", out[0]);
    r.apply(&mut state, &out[0].effects);
    let with = r.tax(&ctx(2026, &alive, &state), &parts);
    let taxable = line(&with, "Taxable part of Social Security benefits").map_or(0.0, |(b, _)| b);
    assert!(close(taxable, 0.0), "{taxable}");
}

#[test]
fn in_the_85_percent_tier_a_dollar_of_pension_costs_one_and_85_hundredths_of_the_rate() {
    // §86(a)(2); Pub. 915 Worksheet 1. Single, born 1958 (65 or over), pension $30,000, benefits
    // $24,000. P = $30,000 + $12,000 = $42,000, over $34,000 by $8,000. Line 13: min($17,000 / 2 …):
    // the first tier is min($12,000, ($42,000 − $25,000) / 2 = $8,500) = $8,500, capped at $4,500;
    // taxable min(0.85 × $24,000 = $20,400, 0.85 × $8,000 + $4,500 = $11,300) = $11,300.
    // AGI $41,300; SD $18,150; senior deduction $6,000 (MAGI below $75,000); TI $17,150; tax
    // $1,240 + 12% × $4,750 = $1,810. A dollar more of pension adds $1.85 of income: 22.2%.
    let alone = rules_for(&[person("a", (1958, 5, 5))], single());
    let parts = income(&[("a", Character::PensionTaxable, 30_000.0), ("a", Character::StatePension, 24_000.0)]);
    let result = tax_2026(&alone, &["a"], &parts);
    assert!(line(&result, "Taxable part of Social Security benefits").is_some_and(|(b, _)| close(b, 11_300.0)));
    assert!(close(result.total, 1_810.0), "{}", result.total);
    let margin = result.margins.get("a").map(|m| m.marginal_rate).unwrap_or(0.0);
    assert!((margin - 0.12 * 1.85).abs() < 1e-6, "{margin}");
}

// ---- Accounts: access (26 U.S.C. §72(t); Pub. 575) ----------------------------------------------

/// One account of `kind`, owned by "a" and holding $100,000, as the hooks see it.
struct One {
    id: String,
    owner: String,
    kind: String,
    role: Role,
    balance: f64,
    pack: PackData,
}

impl One {
    fn new(kind: &str, balance: f64, facts: Value) -> Self {
        let role = match kind {
            ROTH_IRA => Role::TaxFreeWrapper,
            HSA => Role::HealthWrapper,
            _ => Role::PreTaxPension,
        };
        One {
            id: "acct".to_owned(),
            owner: "a".to_owned(),
            kind: kind.to_owned(),
            role,
            balance,
            pack: PackData(facts),
        }
    }

    fn view(&self) -> AccountView<'_> {
        AccountView {
            id: &self.id,
            owner: &self.owner,
            kind: &self.kind,
            role: self.role,
            balance: self.balance,
            cost_basis: None,
            pack: &self.pack,
        }
    }

    fn role_name(&self) -> &'static str {
        match self.role {
            Role::TaxFreeWrapper => "TaxFreeWrapper",
            Role::HealthWrapper => "HealthWrapper",
            _ => "PreTaxPension",
        }
    }

    /// The rules for `who` (id "a") holding this account alone, filing single.
    fn rules(&self, who: Who) -> UsRules {
        let accounts = vec![account(&self.id, "a", &self.kind, self.role_name(), self.balance, self.pack.0.clone())];
        rules(&plan(&household(&[who], Some("tx"), accounts, single())))
    }
}

fn year(tax_year: i32) -> (YearMonth, YearMonth) {
    (YearMonth { year: tax_year, month: 1 }, YearMonth { year: tax_year, month: 12 })
}

#[test]
fn the_rule_of_55_counts_the_calendar_year_of_55_not_the_age_at_separation() {
    // Pub. 575 (2025), "Separation from service": the exception applies to a separation "in or after
    // the year you reached age 55"; 26 U.S.C. §72(t)(2)(A)(v). a was born 20 November 1971 and
    // leaves work in March 2026, aged 54 but in the year she reaches 55. From 2027 (the first period
    // after the separation, us.md §1.3) a 401(k) pays her with no additional tax; an IRA still bears
    // 10% (§72(t)(3)(A)) until 59½.
    let who = || Who { retires: (2026, 3), ..person("a", (1971, 11, 20)) };
    let k = One::new(TRAD_401K, 100_000.0, json!({}));
    let r = k.rules(who());
    let alive = ids(&["a"]);
    let state = r.initial_state();
    assert_eq!(r.access(&ctx(2027, &alive, &state), &k.view()), Access::Open, "401(k) in 2027");
    let ira = One::new(TRAD_IRA, 100_000.0, json!({}));
    let r = ira.rules(who());
    let state = r.initial_state();
    assert_eq!(r.access(&ctx(2027, &alive, &state), &ira.view()), Access::Penalised { rate: 0.10 }, "IRA in 2027");
}

#[test]
fn a_roth_conversion_before_59_and_a_half_is_income_with_no_additional_tax() {
    // 26 U.S.C. §408A(d)(3)(A)(i)–(ii): a conversion is included in gross income and "section 72(t)
    // shall not apply". a is 45. $30,000 converted from a traditional IRA is $30,000 of ordinary
    // income, none of it an early distribution.
    let accounts = vec![
        account("ira", "a", TRAD_IRA, "PreTaxPension", 100_000.0, json!({})),
        account("roth", "a", ROTH_IRA, "TaxFreeWrapper", 0.0, json!({ "contribution_basis": 0.0 })),
    ];
    let r = rules(&plan(&household(&[person("a", (1981, 5, 1))], Some("tx"), accounts, single())));
    let ira = One { id: "ira".to_owned(), ..One::new(TRAD_IRA, 100_000.0, json!({})) };
    let roth = One { id: "roth".to_owned(), ..One::new(ROTH_IRA, 0.0, json!({ "contribution_basis": 0.0 })) };
    let alive = ids(&["a"]);
    let state = r.initial_state();
    let parts = r.characterise_conversion(&ctx(2026, &alive, &state), &ira.view(), &roth.view(), 30_000.0);
    let parts: IncomeParts = parts.unwrap();
    let of = |c: &Character| parts.parts.iter().filter(|(_, ch, _)| ch == c).map(|(_, _, a)| a).sum::<f64>();
    assert!(close(of(&Character::PensionTaxable), 30_000.0), "{:?}", parts.parts);
    assert!(close(of(&Character::Other(EARLY_DISTRIBUTION.to_owned())), 0.0), "{:?}", parts.parts);
}

// ---- Accounts: required minimum distributions (26 CFR 1.401(a)(9)-2, -5, -9) ---------------------

/// The RMD for 2026 + `offset` of a traditional IRA whose 31 December balance before was `prior`.
fn rmd(birth: (i32, u8, u8), tax_year: i32, prior: f64) -> f64 {
    let ira = One::new(TRAD_IRA, prior, json!({ "prior_year_end_balance": prior }));
    let r = ira.rules(person("a", birth));
    let alive = ids(&["a"]);
    let state = r.initial_state();
    r.required_withdrawals(&ctx(tax_year, &alive, &state), &[ira.view()]).iter().map(|(_, a)| a).sum()
}

#[test]
fn rmds_divide_last_year_s_balance_by_the_uniform_lifetime_table() {
    // 26 CFR 1.401(a)(9)-9(c), Table 2 (eCFR, read 2026-12-21): 74 → 25.5, 80 → 20.2, 85 → 16.0,
    // 90 → 12.2, 95 → 8.9, 100 → 6.4. The divisor is the age on the birthday in the distribution
    // year (§1.401(a)(9)-5(c)(1)). A $100,000 balance at the previous 31 December, for 2026.
    for (age, divisor) in [(74, 25.5), (80, 20.2), (85, 16.0), (90, 12.2), (95, 8.9), (100, 6.4)] {
        let got = rmd((2026 - age, 8, 15), 2026, 100_000.0);
        assert!(close(got, 100_000.0 / divisor), "age {age}: {got}, not {}", 100_000.0 / divisor);
    }
}

#[test]
fn someone_born_in_1959_starts_rmds_at_73_and_someone_born_in_1960_at_75() {
    // 26 U.S.C. §401(a)(9)(C)(v); 26 CFR 1.401(a)(9)-2(b)(2), which leaves (v) "[Reserved]" for
    // 1959. The proposed regulations of 19 July 2024, 89 FR 58644, propose §1.401(a)(9)-2(b)(2)(v):
    // "In the case of an employee born in 1959, the applicable age is age 73" (Federal Register text,
    // read 2026-12-21). So born 1959: none at 72 (2031), 73 in 2032: $100,000 / 26.5. Born 1960:
    // none at 73 or 74 (2033, 2034), the first at 75 in 2035: $100,000 / 24.6.
    assert!(close(rmd((1959, 6, 15), 2031, 100_000.0), 0.0));
    assert!(close(rmd((1959, 6, 15), 2032, 100_000.0), 100_000.0 / 26.5));
    assert!(close(rmd((1960, 6, 15), 2034, 100_000.0), 0.0));
    assert!(close(rmd((1960, 6, 15), 2035, 100_000.0), 100_000.0 / 24.6));
}

// ---- Accounts: contribution limits for 2026 (Notice 2025-67; Rev. Proc. 2025-19) ---------------

/// The pack's answer, for 2026, to one request on a lone account of `kind` for `who` with `pay`.
fn ask(
    who: Who,
    kind: &str,
    facts: Value,
    pay: f64,
    employee: f64,
    employer: Option<EmployerRule>,
) -> ContributionResult {
    let acct = One::new(kind, 0.0, facts);
    let accounts = vec![account(&acct.id, "a", kind, acct.role_name(), 0.0, acct.pack.0.clone())];
    let mut p = plan(&household(&[who], Some("tx"), accounts, single()));
    let employer_amount = employer.as_ref().map_or(0.0, |e| e.fixed_percent * pay);
    if let Some(rule) = employer
        && let Some(a) = p.accounts.iter_mut().find(|a| a.account.id == acct.id)
    {
        a.policy.employer = Some(rule);
    }
    let r = rules(&p);
    let alive = ids(&["a"]);
    let state: PackState = r.initial_state();
    let req = ContributionRequest { account: acct.id.clone(), employee, employer: employer_amount, months: year(2026) };
    let out =
        r.contribute(&ctx(2026, &alive, &state), &income(&[("a", Character::Earnings, pay)]), &[acct.view()], &[req]);
    out.into_iter().next().unwrap()
}

/// The most "a" may pay in 2026 into a lone account of `kind`, as the pack says.
fn maximum(who: Who, kind: &str, facts: Value, pay: f64) -> Option<f64> {
    let acct = One::new(kind, 0.0, facts);
    let r = acct.rules(who);
    let alive = ids(&["a"]);
    let state = r.initial_state();
    r.contribution_maximum(
        &ctx(2026, &alive, &state),
        &income(&[("a", Character::Earnings, pay)]),
        &acct.view(),
        year(2026),
    )
}

#[test]
fn the_catch_up_follows_the_age_reached_by_the_end_of_the_year() {
    // 26 U.S.C. §414(v)(5)(A): an eligible participant "would attain age 50 by the end of the
    // taxable year"; §414(v)(2)(E)(i): the higher amount for one who attains 60 but not 64 by then.
    // Notice 2025-67: $24,500, $8,000 from 50, $11,250 at 60–63. With $200,000 of pay, asking
    // $40,000 of a 401(k):
    // - born 31 December 1976, 50 on the last day of 2026: $32,500;
    // - born 2 January 1977, 50 in 2027: $24,500;
    // - born 30 December 1966, 60 in 2026: $35,750;
    // - born 2 January 1962, 64 in 2026: back to $32,500.
    for (birth, accepted) in
        [((1976, 12, 31), 32_500.0), ((1977, 1, 2), 24_500.0), ((1966, 12, 30), 35_750.0), ((1962, 1, 2), 32_500.0)]
    {
        let out = ask(person("a", birth), TRAD_401K, json!({}), 200_000.0, 40_000.0, None);
        assert!(close(out.cost_to_member, accepted), "born {birth:?}: {}", out.cost_to_member);
    }
}

#[test]
fn the_415c_limit_is_pay_when_pay_is_lower_and_leaves_out_the_catch_up() {
    // 26 U.S.C. §415(c)(1): annual additions no more than the lesser of $72,000 (Notice 2025-67) and
    // 100% of compensation; §414(v)(3)(A): catch-ups are not counted. a, 52, earns $40,000, defers
    // $32,500 ($24,500 + the $8,000 catch-up); the employer asks 50% of pay, $20,000. Additions
    // counted: $24,500 + employer ≤ $40,000, so the employer may add $15,500 and $4,500 is refused.
    let rule = EmployerRule { fixed_percent: 0.5, tiers: Vec::new() };
    let out = ask(person("a", (1974, 5, 1)), TRAD_401K, json!({}), 40_000.0, 32_500.0, Some(rule));
    assert!(close(out.cost_to_member, 32_500.0), "{}", out.cost_to_member);
    assert!(close(out.to_pot - out.cost_to_member, 15_500.0), "employer {}", out.to_pot - out.cost_to_member);
    assert!(close(out.refused, 4_500.0), "{}", out.refused);
}

#[test]
fn the_roth_ira_limit_with_its_catch_up_phases_out_and_rounds_up_to_ten_dollars() {
    // Notice 2025-67: $7,500 and the $1,100 catch-up at 50; single phase-out $153,000–$168,000.
    // Pub. 590-A Worksheet 2-2, lines 5–8: the limit with catch-up, $8,600, less $8,600 × ($160,000
    // − $153,000) / $15,000 = $4,013.33, is $4,586.67, rounded up to $4,590 (26 U.S.C.
    // §408A(c)(3)(A), taking §219(g)(2)(C)). a is 56.
    let max = maximum(person("a", (1970, 3, 3)), ROTH_IRA, json!({ "contribution_basis": 0.0 }), 160_000.0);
    assert!(max.is_some_and(|m| close(m, 4_590.0)), "{max:?}");
    // And the traditional IRA with no plan at work: the whole $8,600, but no more than pay
    // (§219(b)(1)): with $5,000 of pay, $5,000.
    let max = maximum(person("a", (1970, 3, 3)), TRAD_IRA, json!({}), 5_000.0);
    assert!(max.is_some_and(|m| close(m, 5_000.0)), "{max:?}");
}

#[test]
fn hsa_and_simple_ira_limits_with_their_catch_ups() {
    // Rev. Proc. 2025-19 §2.01: family coverage $8,750; 26 U.S.C. §223(b)(3): $1,000 more from 55.
    // a is 56 and covered all year: $9,750. Self-only, aged 40: $4,400.
    let family = json!({ "coverage": "family", "hdhp_coverage": true });
    let max = maximum(person("a", (1970, 3, 3)), HSA, family, 80_000.0);
    assert!(max.is_some_and(|m| close(m, 9_750.0)), "{max:?}");
    let alone = json!({ "coverage": "self_only", "hdhp_coverage": true });
    let max = maximum(person("a", (1986, 3, 3)), HSA, alone, 80_000.0);
    assert!(max.is_some_and(|m| close(m, 4_400.0)), "{max:?}");
    // Notice 2025-67: SIMPLE $17,000, catch-up $5,250 at 60–63 (§414(v)(2)(E)(ii)): at 60, $22,250.
    // A plan with the higher limit (§408(p)(2)(E)(i)(I) or (II)): $18,100 and $3,850 at 50 or over
    // (§414(v)(2)(B)(iii)): at 52, $21,950.
    let max = maximum(person("a", (1966, 3, 3)), SIMPLE_IRA, json!({}), 80_000.0);
    assert!(max.is_some_and(|m| close(m, 22_250.0)), "{max:?}");
    let max = maximum(person("a", (1974, 3, 3)), SIMPLE_IRA, json!({ "higher_limit": true }), 80_000.0);
    assert!(max.is_some_and(|m| close(m, 21_950.0)), "{max:?}");
}

// ---- Social Security: claiming age (42 U.S.C. §402(q), (w); 20 CFR 404.311) ---------------------

fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

#[test]
fn a_claim_at_62_and_a_month_is_59_months_early() {
    // 20 CFR 404.311(a)(2): before full retirement age, entitlement starts with the first month
    // "throughout which" all requirements are met; 404.2(c)(4): an age is attained the day before
    // the birthday. Born 15 May 1964: 62 on 14 May 2026, so June 2026 is the first month. Full
    // retirement age 67 (42 U.S.C. §416(l)), attained 14 May 2031: May 2031. June 2026 to May 2031
    // is 59 months: 36 × 5/9% + 23 × 5/12% = 20% + 9.5833% (§402(q)(1), (q)(9)), factor 0.704167.
    let factor = claim_factor(date(1964, 5, 15), ym(2026, 6));
    assert!((factor - (1.0 - 0.20 - 23.0 * 5.0 / 1_200.0)).abs() < 1e-9, "{factor}");
}

#[test]
fn someone_born_on_1_january_1960_takes_the_1959_full_retirement_age() {
    // 20 CFR 404.2(c)(4): born 1 January 1960, a person attains 62 on 31 December 2021, so §416(l)
    // puts them in the row of those reaching 62 in 2021: 66 and 10 months. They attain it on 31
    // October 2026 (the day before 1 November 2026): October 2026. Their first month at 62 is
    // January 2022, the first month throughout which they are 62 (404.311(a)(2)). January 2022 to
    // October 2026 is 57 months: 20% + 21 × 5/12% = 28.75%, factor 0.7125. Born 2 January 1960, the
    // full retirement age is 67 (January 2027); January 2022 is then 60 months early: 0.70.
    let factor = claim_factor(date(1960, 1, 1), ym(2022, 1));
    assert!((factor - 0.7125).abs() < 1e-9, "{factor}");
    let factor = claim_factor(date(1960, 1, 2), ym(2022, 1));
    assert!((factor - 0.70).abs() < 1e-9, "{factor}");
}

#[test]
fn delayed_credits_count_each_month_from_full_retirement_age_to_70() {
    // 42 U.S.C. §402(w)(1), (6)(D): 2/3 of 1% a month for those reaching 62 after 2004.
    // Born 15 March 1961: full retirement age 67, March 2028. A claim in August 2029 is 17 months
    // later: 1 + 17 × 2/300 = 1.113333.
    let factor = claim_factor(date(1961, 3, 15), ym(2029, 8));
    assert!((factor - (1.0 + 17.0 * 2.0 / 300.0)).abs() < 1e-9, "{factor}");
    // Born 10 July 1958: full retirement age 66 and 8 months (§416(l)), attained 9 March 2025: March
    // 2025. At 70, July 2028: 40 months, 1 + 40 × 2/300 = 1.266667. A later claim adds nothing
    // (§402(w)(2)(A)).
    let factor = claim_factor(date(1958, 7, 10), ym(2028, 7));
    assert!((factor - (1.0 + 40.0 * 2.0 / 300.0)).abs() < 1e-9, "{factor}");
}

// ---- Social Security: the widow(er)'s benefit (42 U.S.C. §402(e); POMS RS 00615.320) -------------

#[test]
fn a_survivor_s_reduction_runs_from_60_to_the_survivor_full_retirement_age() {
    // 42 U.S.C. §402(q)(9)(B): 28.5% at 60, falling by the month to nothing at the survivor full
    // retirement age. §416(l) at 60: born 1962 or later, 67; born 1961, 66 and 10 months.
    // - Born 15 March 1966: 60 in March 2026, survivor full retirement age March 2033 (84 months).
    //   Starting March 2029, 48 months early: 28.5% × 48 / 84 = 16.2857%, factor 0.837143.
    // - Born 20 June 1961: 60 in June 2021, survivor full retirement age April 2028 (82 months).
    //   Starting June 2026, 22 months early: 28.5% × 22 / 82 = 7.6463%, factor 0.923537.
    let f = survivor_factor(date(1966, 3, 15), ym(2029, 3));
    assert!((f - (1.0 - 0.285 * 48.0 / 84.0)).abs() < 1e-9, "{f}");
    let f = survivor_factor(date(1961, 6, 20), ym(2026, 6));
    assert!((f - (1.0 - 0.285 * 22.0 / 82.0)).abs() < 1e-9, "{f}");
}

#[test]
fn the_widow_s_limit_applies_after_the_reduction_for_the_survivor_s_age() {
    // #84 comment (from #126): which comes first? POMS RS 00615.320 A.3 (read 2026-12-21): "The
    // RIB LIM will apply when the WIB after adjustment for the family maximum and reduction for age
    // is more than BOTH 82 1/2 percent of the NH's death PIA and the RIB". So the survivor's age
    // reduction comes first, then the limit (20 CFR 404.338(c)).
    // PIA $2,000; the deceased claimed at 62 with a full retirement age of 67 (factor 0.70), so the
    // limit is the larger of $1,400 and 82½% × $2,000 = $1,650.
    // - Survivor at full retirement age: $2,000, limited to $1,650.
    // - Survivor at 60: $2,000 × 0.715 = $1,430, under the limit, so $1,430. (The other order would
    //   give $1,650 × 0.715 = $1,179.75.)
    assert!(close(widow_benefit(2_000.0, 0.70, 1.0), 1_650.0));
    assert!(close(widow_benefit(2_000.0, 0.70, 0.715), 1_430.0));
}

/// a, born 2 March 1960, claims at 62 in March 2022 and dies at 70 in March 2030; b, born 15 April
/// 1975, survives and is 60 five years later. a's PIA is $3,000 a month.
fn widow_household() -> Household {
    let a = Who { life_expectancy: 70, ..person("a", (1960, 3, 2)) };
    let mut h = household(&[a, person("b", (1975, 4, 15))], Some("tx"), Vec::new(), joint());
    h.entitlements.push(
        serde_json::from_value(json!({
            "id": "ss_a", "owner": "a", "name": "Social Security", "kind": "us.social_security",
            "pack": { "benefit_at_full_retirement_age": 3_000.0 },
        }))
        .unwrap(),
    );
    h.scenarios[0].entitlements.insert(
        "ss_a".to_owned(),
        serde_json::from_value(json!({ "pack": { "claim_month": { "year": 2022, "month": 3 } } })).unwrap(),
    );
    h
}

#[test]
fn a_survivor_at_60_of_an_early_claimer_is_reduced_for_age_and_not_held_to_the_limit() {
    // a claimed 60 months early: 70% (§402(q)). b attains 60 on 14 April 2035 (20 CFR 404.2(c)(4))
    // and may be entitled from that month: 20 CFR 404.337(a) needs only "the first month … in which
    // you meet all other requirements", not a month throughout which (contrast 404.311(a)(2) for
    // the own benefit), and 404.335(c) needs "at least 60". At 60 the reduction is the full 28.5%:
    // $3,000 × 0.715 = $2,145, under the limit of $2,475 (82½%), so $2,145 a month (POMS RS
    // 00615.320 A.3). a dies in March 2030, five years earlier, so the benefit waits for b's age,
    // not the death: it starts in April 2035, not April 2030.
    let found: Vec<CashFlowStream> = rules(&plan(&widow_household())).entitlement_streams().streams;
    let survivor = found.iter().find(|s| s.id == "ss_a.survivor").unwrap();
    assert_eq!(survivor.start, StreamBoundary::Date(ym(2035, 4)));
    assert!(close(survivor.annual_amount, 2_145.0 * 12.0), "{}", survivor.annual_amount);
}
