//! #81: the US account rules (us.md §4–§6, §11). Each expected value is the 2026 figure us.md
//! cites (§11.1–§11.6, figures.rs), worked through step by step in the test, or a relation.

use retirecraft_core::model::account::{Contribution, ContributionRule, EmployerRule, MatchTier, Role};
use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{GrowthRule, StreamBoundary};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::{
    Access, AccountView, Character, ContributionRequest, ContributionResult, Growth, IncomeBreakdown, IncomeParts,
    Jurisdiction, PackData, PackState, Rules, Succession, YearMonth,
};
use retirecraft_juris_us::kinds::{
    GOV_457B, HSA, ROTH_401K, ROTH_IRA, SAVINGS, SEP_IRA, SIMPLE_IRA, TAXABLE, TRAD_401K, TRAD_IRA,
};
use retirecraft_juris_us::rules::{INHERITED_AS_OWN_UNDER_59_HALF, UsState};
use retirecraft_juris_us::{UsPack, UsRules};
use serde_json::{Value, json};

use crate::support::{Who, account, ctx, figures, household, joint, person, plan, rules, single};

/// One account as the hooks see it.
struct Acct {
    id: String,
    owner: String,
    kind: String,
    role: Role,
    balance: f64,
    basis: Option<f64>,
    pack: PackData,
}

impl Acct {
    fn view(&self) -> AccountView<'_> {
        AccountView {
            id: &self.id,
            owner: &self.owner,
            kind: &self.kind,
            role: self.role,
            balance: self.balance,
            cost_basis: self.basis,
            pack: &self.pack,
        }
    }
}

fn role_of(kind: &str) -> Role {
    match kind {
        ROTH_401K | ROTH_IRA => Role::TaxFreeWrapper,
        HSA => Role::HealthWrapper,
        TAXABLE => Role::Taxable,
        SAVINGS => Role::Cash,
        _ => Role::PreTaxPension,
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::TaxFreeWrapper => "TaxFreeWrapper",
        Role::HealthWrapper => "HealthWrapper",
        Role::Taxable => "Taxable",
        Role::Cash => "Cash",
        _ => "PreTaxPension",
    }
}

/// An account `id` of `kind`, owned by `owner`, holding `balance`, with account facts `facts`.
fn acct(id: &str, owner: &str, kind: &str, balance: f64, facts: Value) -> Acct {
    Acct {
        id: id.to_owned(),
        owner: owner.to_owned(),
        kind: kind.to_owned(),
        role: role_of(kind),
        balance,
        basis: None,
        pack: PackData(facts),
    }
}

/// The plan for `people` holding `accts`, filing as `filing`.
fn plan_of(people: Vec<Who>, accts: &[Acct], filing: Value) -> Plan {
    let accounts = accts
        .iter()
        .map(|a| account(&a.id, &a.owner, &a.kind, role_name(a.role), a.balance, a.pack.0.clone()))
        .collect();
    plan(&household(&people, Some("tx"), accounts, filing))
}

/// Sets the employer's rule on account `id`.
fn employer(plan: &mut Plan, id: &str, rule: EmployerRule) {
    if let Some(a) = plan.accounts.iter_mut().find(|a| a.account.id == id) {
        a.policy.employer = Some(rule);
    }
}

/// Earnings of `amount` for each person.
fn earned(people: &[(&str, f64)]) -> IncomeBreakdown {
    let mut income = IncomeBreakdown::default();
    for (p, amount) in people {
        income.by_person.entry((*p).to_owned()).or_default().insert(Character::Earnings, *amount);
    }
    income
}

fn year(tax_year: i32) -> (YearMonth, YearMonth) {
    (YearMonth { year: tax_year, month: 1 }, YearMonth { year: tax_year, month: 12 })
}

fn request(account: &str, employee: f64, employer: f64) -> ContributionRequest {
    ContributionRequest { account: account.to_owned(), employee, employer, months: year(2026) }
}

/// The pack's answer to `reqs` in 2026 for `accts`, with `income`.
fn contribute(
    rules: &UsRules,
    alive: &[String],
    state: &PackState,
    income: &IncomeBreakdown,
    accts: &[Acct],
    reqs: &[ContributionRequest],
) -> Vec<ContributionResult> {
    let views: Vec<AccountView> = accts.iter().map(Acct::view).collect();
    rules.contribute(&ctx(2026, alive, state), income, &views, reqs)
}

fn warned(r: &ContributionResult, code: &str) -> bool {
    r.warnings.iter().any(|w| w.code == code)
}

fn amount(parts: &IncomeParts, character: &Character) -> f64 {
    parts.parts.iter().filter(|(_, c, _)| c == character).map(|(_, _, a)| a).sum()
}

fn alive(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

// ---- Contributions (us.md §11) ----------------------------------------------------------------

#[test]
fn the_catch_up_adds_to_the_deferral_limit_by_age_and_the_excess_is_refused() {
    // us.md §11.1, 2026: the §402(g) limit is $24,500; the catch-up is $8,000 from 50 and $11,250
    // for those reaching 60 to 63 in the year. Each asks $50,000 from $200,000 of pay.
    let cases = [
        ((1981, 5, 1), 24_500.0),            // 45 in 2026: no catch-up
        ((1974, 5, 1), 24_500.0 + 8_000.0),  // 52: 32,500
        ((1965, 5, 1), 24_500.0 + 11_250.0), // 61: 35,750
        ((1961, 5, 1), 24_500.0 + 8_000.0),  // 65: back to the catch-up from 50
    ];
    for (birth, accepted) in cases {
        let accts = [acct("k", "ann", TRAD_401K, 10_000.0, json!({}))];
        let r = rules(&plan_of(vec![person("ann", birth)], &accts, single()));
        let state = r.initial_state();
        let out = contribute(
            &r,
            &alive(&["ann"]),
            &state,
            &earned(&[("ann", 200_000.0)]),
            &accts,
            &[request("k", 50_000.0, 0.0)],
        );
        let res = &out[0];
        assert!(close(res.cost_to_member, accepted), "born {birth:?}: {}", res.cost_to_member);
        assert!(close(res.refused, 50_000.0 - accepted), "born {birth:?}: {}", res.refused);
        assert!(warned(res, "us.deferral_limit"), "born {birth:?}");
    }
}

#[test]
fn the_deferral_limit_is_shared_across_a_person_s_401k_accounts_and_the_457b_has_its_own() {
    // us.md §11.1 [S39 §402(g)(1)]; the 457(b) limit is separate [S18 §457(c)].
    let accts = [
        acct("a", "ann", TRAD_401K, 0.0, json!({})),
        acct("b", "ann", ROTH_401K, 0.0, json!({})),
        acct("g", "ann", GOV_457B, 0.0, json!({})),
    ];
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
    let state = r.initial_state();
    let reqs = [request("a", 20_000.0, 0.0), request("b", 10_000.0, 0.0), request("g", 24_500.0, 0.0)];
    let out = contribute(&r, &alive(&["ann"]), &state, &earned(&[("ann", 200_000.0)]), &accts, &reqs);
    // 24,500 − 20,000 = 4,500 left for the Roth 401(k); the 457(b) takes its own 24,500.
    assert!(close(out[0].cost_to_member, 20_000.0));
    assert!(close(out[1].cost_to_member, 4_500.0), "{}", out[1].cost_to_member);
    assert!(close(out[2].cost_to_member, 24_500.0), "{}", out[2].cost_to_member);
}

#[test]
fn a_deferral_never_exceeds_pay() {
    // us.md §11.1 [S39 §402(g)]: a deferral comes out of pay. $10,000 of pay, $15,000 asked.
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({}))];
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
    let state = r.initial_state();
    let out =
        contribute(&r, &alive(&["ann"]), &state, &earned(&[("ann", 10_000.0)]), &accts, &[request("k", 15_000.0, 0.0)]);
    assert!(close(out[0].cost_to_member, 10_000.0));
    assert!(close(out[0].refused, 5_000.0));
}

#[test]
fn under_the_roth_catch_up_rule_a_pre_tax_catch_up_is_refused_and_a_roth_one_is_not() {
    // us.md §11.1 [S40 §414(v)(7)]: wages over $150,000 the year before. At 52, $30,000 asked:
    // 24,500 ordinary, and the 5,500 catch-up only if it is Roth.
    for (kind, accepted) in [(TRAD_401K, 24_500.0), (ROTH_401K, 30_000.0)] {
        let accts = [acct("k", "ann", kind, 0.0, json!({}))];
        let mut p = plan_of(vec![person("ann", (1974, 5, 1))], &accts, single());
        p.people[0].person.pack = PackData(json!({ "prior_year_wages_over_roth_threshold": true }));
        let r = rules(&p);
        let state = r.initial_state();
        let out = contribute(
            &r,
            &alive(&["ann"]),
            &state,
            &earned(&[("ann", 200_000.0)]),
            &accts,
            &[request("k", 30_000.0, 0.0)],
        );
        assert!(close(out[0].cost_to_member, accepted), "{kind}: {}", out[0].cost_to_member);
        assert_eq!(warned(&out[0], "us.roth_catch_up_required"), kind == TRAD_401K, "{kind}");
    }
}

#[test]
fn the_match_follows_what_the_member_is_allowed_to_pay() {
    // us.md §11.3, #50: a 50% match on the first 6% of $100,000 of pay. The first 401(k) takes
    // $20,500 of the $24,500 limit, so the second may take $4,000 of its $6,000 (6%).
    // Match asked: 6% × 50% × 100,000 = 3,000. Match on what is accepted: 4% × 50% × 100,000 = 2,000.
    let accts = [acct("a", "ann", TRAD_401K, 0.0, json!({})), acct("b", "ann", TRAD_401K, 0.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    employer(
        &mut p,
        "b",
        EmployerRule { fixed_percent: 0.0, tiers: vec![MatchTier { employee_percent: 0.06, match_percent: 0.5 }] },
    );
    let r = rules(&p);
    let state = r.initial_state();
    let reqs = [request("a", 20_500.0, 0.0), request("b", 6_000.0, 3_000.0)];
    let out = contribute(&r, &alive(&["ann"]), &state, &earned(&[("ann", 100_000.0)]), &accts, &reqs);
    let b = &out[1];
    assert!(close(b.cost_to_member, 4_000.0), "{}", b.cost_to_member);
    assert!(close(b.to_pot - b.cost_to_member, 2_000.0), "employer {}", b.to_pot - b.cost_to_member);
    assert!(warned(b, "us.match_follows_member"));
}

#[test]
fn the_employer_fills_only_what_415c_leaves_after_the_deferral() {
    // us.md §11.2 [S41 §415(c)(1)]: the lesser of $72,000 and pay. $300,000 of pay, $24,500
    // deferred, the employer asks 20% = 60,000. Room: 72,000 − 24,500 = 47,500; 12,500 refused.
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    employer(&mut p, "k", EmployerRule { fixed_percent: 0.2, tiers: Vec::new() });
    let r = rules(&p);
    let state = r.initial_state();
    let out = contribute(
        &r,
        &alive(&["ann"]),
        &state,
        &earned(&[("ann", 300_000.0)]),
        &accts,
        &[request("k", 24_500.0, 60_000.0)],
    );
    assert!(close(out[0].to_pot, 24_500.0 + 47_500.0), "{}", out[0].to_pot);
    assert!(close(out[0].refused, 12_500.0), "{}", out[0].refused);
    assert!(warned(&out[0], "us.annual_additions_limit"));
}

#[test]
fn employer_money_asked_into_a_roth_401k_is_refused_with_a_warning() {
    // us.md §11.3, §8 U8: the employer's share lands pre-tax; the pack can't send it there.
    let accts = [acct("k", "ann", ROTH_401K, 0.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    employer(&mut p, "k", EmployerRule { fixed_percent: 0.03, tiers: Vec::new() });
    let r = rules(&p);
    let state = r.initial_state();
    let out = contribute(
        &r,
        &alive(&["ann"]),
        &state,
        &earned(&[("ann", 100_000.0)]),
        &accts,
        &[request("k", 5_000.0, 3_000.0)],
    );
    assert!(close(out[0].to_pot, 5_000.0));
    assert!(close(out[0].refused, 3_000.0));
    assert!(warned(&out[0], "us.employer_to_pre_tax"));
}

#[test]
fn the_ira_deduction_phases_out_on_agi_net_of_the_year_s_deferrals() {
    // us.md §11.4 [S42 §219(g)]: single, an active participant (she defers $10,000 into a 401(k)).
    // MAGI = 96,000 − 10,000 = 86,000, halfway through 81,000–91,000, so the $7,500 limit is
    // 7,500 − 7,500 × 5,000 / 10,000 = 3,750 (a multiple of $10, over the $200 floor).
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({})), acct("i", "ann", TRAD_IRA, 0.0, json!({}))];
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
    let state = r.initial_state();
    // The IRA request first: the pack still works it out after the deferral.
    let reqs = [request("i", 7_500.0, 0.0), request("k", 10_000.0, 0.0)];
    let out = contribute(&r, &alive(&["ann"]), &state, &earned(&[("ann", 96_000.0)]), &accts, &reqs);
    assert!(close(out[0].cost_to_member, 3_750.0), "{}", out[0].cost_to_member);
    assert!(close(out[0].refused, 3_750.0));
    assert!(warned(&out[0], "us.ira_not_deductible"));
}

#[test]
fn the_ira_deduction_sees_social_security_taxed_on_income_after_deferrals() {
    // us.md §11.4, §12.7: single, an active participant (she defers $10,000 into a 401(k)), with
    // $53,000 of wages and B = $60,000 of Social Security. The IRA's MAGI is AGI with §86 worked
    // on income after the deferral [S42 §219(g)(3)(A)]:
    // M = 53,000 − 10,000 = 43,000; P = 43,000 + 30,000 = 73,000 > $34,000. First tier
    // min(30,000, 19,500) = 19,500; taxable = min(0.85 × 60,000 = 51,000, 0.85 × 39,000 +
    // min(19,500, 4,500)) = 33,150 + 4,500 = 37,650. MAGI = 43,000 + 37,650 = 80,650, below the
    // $81,000 start of the 2026 phase-out (§11.4 [S34]), so the whole $7,500 is deductible.
    // Working §86 on the gross $53,000 and taking the deferral off afterwards would give P =
    // 83,000, taxable 0.85 × 49,000 + 4,500 = 46,150 (under the 51,000 cap), and MAGI 53,000 +
    // 46,150 − 10,000 = 89,150: inside 81,000–91,000, a reduction of 7,500 × 8,150 / 10,000 =
    // 6,112.50, rounded down to 6,110, leaving $1,390.
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({})), acct("i", "ann", TRAD_IRA, 0.0, json!({}))];
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
    let state = r.initial_state();
    let mut income = earned(&[("ann", 53_000.0)]);
    income.by_person.entry("ann".to_owned()).or_default().insert(Character::StatePension, 60_000.0);
    let reqs = [request("i", 7_500.0, 0.0), request("k", 10_000.0, 0.0)];
    let out = contribute(&r, &alive(&["ann"]), &state, &income, &accts, &reqs);
    assert!(close(out[0].cost_to_member, 7_500.0), "{}", out[0].cost_to_member);
    assert!(close(out[0].refused, 0.0), "{}", out[0].refused);
}

#[test]
fn an_hsa_counts_only_the_months_before_medicare_and_credits_the_excess_with_a_warning() {
    // us.md §11.6 [S44 §223(b)(1)–(3), (b)(7)]: self-only, 2026, $4,400 a year and $1,000 from 55.
    // Ann turns 65 in July 2026, so January to June count: 6/12 × (4,400 + 1,000) = 2,700.
    // us.md doesn't say to refuse the excess, so the 2,300 over is credited and named.
    let facts = json!({ "coverage": "self_only", "hdhp_coverage": true });
    let accts = [acct("h", "ann", HSA, 0.0, facts)];
    let r = rules(&plan_of(vec![person("ann", (1961, 7, 10))], &accts, single()));
    let state = r.initial_state();
    let out =
        contribute(&r, &alive(&["ann"]), &state, &earned(&[("ann", 50_000.0)]), &accts, &[request("h", 5_000.0, 0.0)]);
    assert!(close(out[0].to_pot, 5_000.0));
    assert!(close(out[0].refused, 0.0));
    let hsa_limit = out[0].warnings.iter().find(|w| w.code == "us.hsa_limit").map(|w| w.data.clone());
    assert_eq!(hsa_limit, Some(json!({ "room": 2_700.0, "outcome": "credited", "credited": 2_300.0 })));
    // The same as the maximum the member may pay.
    let max = r.contribution_maximum(&ctx(2026, &alive(&["ann"]), &state), &earned(&[]), &accts[0].view(), year(2026));
    assert!(max.is_some_and(|m| close(m, 2_700.0)), "{max:?}");
}

#[test]
fn a_pre_tax_contribution_lowers_the_tax_and_a_roth_one_does_not() {
    // us.md §11.7: a deferral to a traditional 401(k) comes off income; a Roth deferral doesn't.
    let tax_after = |kind: &str| {
        let accts = [acct("k", "ann", kind, 0.0, json!({}))];
        let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
        let mut state = r.initial_state();
        let income = earned(&[("ann", 80_000.0)]);
        let people = alive(&["ann"]);
        for res in contribute(&r, &people, &state, &income, &accts, &[request("k", 10_000.0, 0.0)]) {
            r.apply(&mut state, &res.effects);
        }
        r.tax(&ctx(2026, &people, &state), &income).total
    };
    let none = {
        let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &[], single()));
        let state = r.initial_state();
        r.tax(&ctx(2026, &alive(&["ann"]), &state), &earned(&[("ann", 80_000.0)])).total
    };
    assert!(tax_after(TRAD_401K) < none);
    assert!(close(tax_after(ROTH_401K), none));
}

// ---- PackMaximum (us.md §11.8) ------------------------------------------------------------------

#[test]
fn the_pack_maximum_is_the_room_left_in_law() {
    let people = alive(&["ann"]);
    // A 401(k) at 61 with $200,000 of pay: 24,500 + 11,250 = 35,750.
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({})), acct("s", "ann", SEP_IRA, 0.0, json!({}))];
    let r = rules(&plan_of(vec![person("ann", (1965, 5, 1))], &accts, single()));
    let state = r.initial_state();
    let c = ctx(2026, &people, &state);
    let pay = earned(&[("ann", 200_000.0)]);
    let max = r.contribution_maximum(&c, &pay, &accts[0].view(), year(2026));
    assert!(max.is_some_and(|m| close(m, 35_750.0)), "{max:?}");
    // A SEP takes only employer money: no member maximum in law, so the core says so.
    assert_eq!(r.contribution_maximum(&c, &pay, &accts[1].view(), year(2026)), None);

    // A Roth IRA, single, at $160,000: 7,500 − 7,500 × (160,000 − 153,000) / 15,000 = 4,000.
    let accts = [acct("r", "ann", ROTH_IRA, 0.0, json!({}))];
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
    let state = r.initial_state();
    let max = r.contribution_maximum(
        &ctx(2026, &people, &state),
        &earned(&[("ann", 160_000.0)]),
        &accts[0].view(),
        year(2026),
    );
    assert!(max.is_some_and(|m| close(m, 4_000.0)), "{max:?}");
}

#[test]
fn the_pack_maximum_is_what_contribute_accepts() {
    // Whatever the pay, asking for the maximum is never cut, and a dollar more is.
    let people = alive(&["ann"]);
    for (birth, kind, pay) in [
        ((1965, 5, 1), TRAD_401K, 30_000.0),
        ((1974, 5, 1), ROTH_401K, 500_000.0),
        ((1981, 5, 1), ROTH_IRA, 158_000.0),
        ((1981, 5, 1), TRAD_IRA, 5_000.0),
    ] {
        let accts = [acct("k", "ann", kind, 0.0, json!({}))];
        let r = rules(&plan_of(vec![person("ann", birth)], &accts, single()));
        let state = r.initial_state();
        let income = earned(&[("ann", pay)]);
        let max = r.contribution_maximum(&ctx(2026, &people, &state), &income, &accts[0].view(), year(2026));
        let Some(max) = max else { panic!("{kind}: no maximum") };
        let at = contribute(&r, &people, &state, &income, &accts, &[request("k", max, 0.0)]);
        assert!(close(at[0].refused, 0.0), "{kind} at {pay}: {}", at[0].refused);
        let over = contribute(&r, &people, &state, &income, &accts, &[request("k", max + 1.0, 0.0)]);
        assert!(over[0].refused > 0.5, "{kind} at {pay}");
    }
}

// ---- Access and the 10% additional tax (us.md §4.3) --------------------------------------------

fn access_of(who: Who, kind: &str, tax_year: i32) -> Access {
    let accts = [acct("a", "ann", kind, 100_000.0, json!({}))];
    let r = rules(&plan_of(vec![who], &accts, single()));
    let state = r.initial_state();
    r.access(&ctx(tax_year, &alive(&["ann"]), &state), &accts[0].view())
}

#[test]
fn before_59_and_a_half_a_traditional_account_bears_the_10_percent_and_after_it_does_not() {
    // us.md §4.3 [S12 §72(t)(1)]: 10% of the gross, which with no basis is the includible amount.
    let ten = Access::Penalised { rate: 0.10 };
    for kind in [TRAD_IRA, TRAD_401K, SEP_IRA] {
        assert_eq!(access_of(person("ann", (1980, 6, 15)), kind, 2026), ten, "{kind} at 45");
        assert_eq!(access_of(person("ann", (1960, 6, 15)), kind, 2026), Access::Open, "{kind} at 65");
    }
    // The Rule of 55 [S12 §72(t)(2)(A)(v)]: retired at 56 in March 2026, from 2027 a 401(k) is
    // open; an IRA is not [S12 §72(t)(3)(A)].
    let retired = || Who { retires: (2026, 3), ..person("ann", (1970, 6, 15)) };
    assert_eq!(access_of(retired(), TRAD_401K, 2027), Access::Open);
    assert_eq!(access_of(retired(), TRAD_IRA, 2027), ten);
    // Retired at 54, in 2024: the Rule of 55 doesn't apply.
    let early = Who { retires: (2024, 3), ..person("ann", (1970, 6, 15)) };
    assert_eq!(access_of(early, TRAD_401K, 2027), ten);
    // A Roth account and an HSA stay open (#66; us.md §4.2).
    assert_eq!(access_of(person("ann", (1980, 6, 15)), ROTH_IRA, 2026), Access::Open);
    assert_eq!(access_of(person("ann", (1980, 6, 15)), HSA, 2026), Access::Open);
}

#[test]
fn a_457b_is_closed_while_working_under_59_and_a_half_and_never_penalised() {
    // us.md §4.3 [S18 §457(d)(1)(A)]: from the calendar year of 59½, or after separation.
    let working = || Who { retires: (2040, 6), ..person("ann", (1980, 6, 15)) };
    assert_eq!(access_of(working(), GOV_457B, 2026), Access::Closed);
    let retired = || Who { retires: (2025, 6), ..person("ann", (1980, 6, 15)) };
    assert_eq!(access_of(retired(), GOV_457B, 2026), Access::Open);
    // Born 15 December 1966: 59½ in June 2026, so 2026 is the calendar year of 59½.
    let late = || Who { retires: (2040, 6), ..person("ann", (1966, 12, 15)) };
    assert_eq!(access_of(late(), GOV_457B, 2025), Access::Closed);
    assert_eq!(access_of(late(), GOV_457B, 2026), Access::Open);
}

#[test]
fn an_early_withdrawal_in_a_projection_bears_10_percent_of_its_gross() {
    // us.md §4.3: Ann is 45 and retired; her only account is a traditional IRA, so the year's
    // spending comes from it and the core charges 10% of the gross (docs/07 §6.1, Penalised).
    let pack = UsPack::new();
    let accounts = vec![account("ira", "ann", TRAD_IRA, "PreTaxPension", 500_000.0, json!({}))];
    let who = Who { retires: (2025, 6), ..person("ann", (1981, 5, 1)) };
    let p = plan(&household(&[who], Some("tx"), accounts, single()));
    let run = prepare_run(&p, &pack, &figures(), &PriceLevel::Constant(0.025)).unwrap();
    let projection = simulate(&run, &FixedReturns::new(StrategyRates::default()), 0);
    let first = &projection.periods[0];
    let drawn = first.withdrawals.get("ira").copied().unwrap_or(0.0);
    assert!(drawn > 0.0);
    assert!(close(first.access_penalties, 0.10 * drawn), "{} on {drawn}", first.access_penalties);
    // Born 1 May 1981, Ann reaches 59½ in November 2040; from 2041, the first year that starts
    // after it, nothing is charged.
    let later = projection.periods.iter().find(|s| s.tax_year == 2041).unwrap();
    assert!(close(later.access_penalties, 0.0));
}

// ---- Required minimum distributions (us.md §5) ----------------------------------------------

fn rmds(who: Who, accts: &[Acct], tax_year: i32) -> Vec<(String, f64)> {
    let r = rules(&plan_of(vec![who], accts, single()));
    let state = r.initial_state();
    let views: Vec<AccountView> = accts.iter().map(Acct::view).collect();
    r.required_withdrawals(&ctx(tax_year, &alive(&["ann"]), &state), &views)
}

#[test]
fn an_rmd_is_the_prior_year_end_balance_over_the_uniform_lifetime_divisor() {
    // us.md §5.1: born 1951–1959, the applicable age is 73. §5.2 Table 2: 73 → 26.5, 75 → 24.6.
    // Born 1953: 73 in 2026, 265,000 / 26.5 = 10,000.
    let facts = json!({ "prior_year_end_balance": 265_000.0 });
    let accts = [acct("ira", "ann", TRAD_IRA, 300_000.0, facts.clone())];
    let out = rmds(person("ann", (1953, 6, 15)), &accts, 2026);
    assert_eq!(out.len(), 1);
    assert!(close(out[0].1, 10_000.0), "{out:?}");
    // Born 1951: 75 in 2026, 246,000 / 24.6 = 10,000.
    let accts = [acct("ira", "ann", TRAD_IRA, 300_000.0, json!({ "prior_year_end_balance": 246_000.0 }))];
    let out = rmds(person("ann", (1951, 6, 15)), &accts, 2026);
    assert!(close(out[0].1, 10_000.0), "{out:?}");
    // Born 1954: 72 in 2026, before the applicable age, so none.
    let accts = [acct("ira", "ann", TRAD_IRA, 300_000.0, facts)];
    assert!(rmds(person("ann", (1954, 6, 15)), &accts, 2026).is_empty());
}

#[test]
fn a_plan_account_s_rmd_waits_for_retirement_and_an_ira_s_does_not() {
    // us.md §5.1 [S22 (b)(1)], §9 Q13: still working at 73, the 401(k) waits; the IRA doesn't.
    let facts = json!({ "prior_year_end_balance": 265_000.0 });
    let accts = [acct("k", "ann", TRAD_401K, 300_000.0, facts.clone()), acct("ira", "ann", TRAD_IRA, 300_000.0, facts)];
    let working = || Who { retires: (2028, 6), ..person("ann", (1953, 6, 15)) };
    let in_2026 = rmds(working(), &accts, 2026);
    assert_eq!(in_2026.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["ira"]);
    // 2028, the year she retires: 75, and 265,000 / 24.6.
    let in_2028 = rmds(working(), &accts, 2028);
    let k = in_2028.iter().find(|(id, _)| id == "k").map(|(_, a)| *a);
    assert!(k.is_some_and(|a| close(a, 265_000.0 / 24.6)), "{in_2028:?}");
}

#[test]
fn an_owner_s_ira_rmds_are_added_together_and_taken_pro_rata_to_balance() {
    // us.md §5.2 [S25 (e)(1)(i), (e)(2)(i)]: 159,000 / 26.5 = 6,000 and 106,000 / 26.5 = 4,000,
    // 10,000 in all, taken in proportion to the balances now, 300,000 : 100,000 → 7,500 and 2,500.
    let accts = [
        acct("a", "ann", TRAD_IRA, 300_000.0, json!({ "prior_year_end_balance": 159_000.0 })),
        acct("b", "ann", SEP_IRA, 100_000.0, json!({ "prior_year_end_balance": 106_000.0 })),
    ];
    let out = rmds(person("ann", (1953, 6, 15)), &accts, 2026);
    let of = |id: &str| out.iter().find(|(a, _)| a == id).map_or(0.0, |(_, v)| *v);
    assert!(close(of("a"), 7_500.0), "{out:?}");
    assert!(close(of("b"), 2_500.0), "{out:?}");
}

#[test]
fn the_rmd_s_share_of_the_balance_rises_with_age_and_never_exceeds_it() {
    let mut last = 0.0;
    for age in 73..=125 {
        let birth = (2026 - age, 6, 15);
        let accts = [acct("ira", "ann", TRAD_IRA, 100_000.0, json!({ "prior_year_end_balance": 100_000.0 }))];
        let who = Who { life_expectancy: 120, ..person("ann", birth) };
        let out = rmds(who, &accts, 2026);
        let share = out.first().map_or(0.0, |(_, a)| *a) / 100_000.0;
        assert!(share >= last && share <= 1.0, "age {age}: {share} after {last}");
        last = share;
    }
}

#[test]
fn in_a_projection_each_year_s_rmd_is_last_year_s_closing_balance_over_the_divisor() {
    // us.md §5.2, §5.3: Ann, born June 1953, 73 in 2026. Spending is met from savings, so the IRA
    // pays its RMD and no more; each later RMD comes from the closing balance end_period records.
    let pack = UsPack::new();
    let accounts = vec![
        account("ira", "ann", TRAD_IRA, "PreTaxPension", 300_000.0, json!({ "prior_year_end_balance": 265_000.0 })),
        account("cash", "ann", SAVINGS, "Cash", 2_000_000.0, json!({})),
    ];
    let p = plan(&household(&[person("ann", (1953, 6, 15))], Some("tx"), accounts, single()));
    let run = prepare_run(&p, &pack, &figures(), &PriceLevel::Constant(0.025)).unwrap();
    let projection = simulate(&run, &FixedReturns::new(StrategyRates::default()), 0);
    let periods = &projection.periods;
    assert!(close(periods[0].required_withdrawals, 10_000.0), "{}", periods[0].required_withdrawals);
    // 2027 at 74: the divisor is 25.5 (us.md §5.2 Table 2).
    let closing = periods[0].balances.get("ira").copied().unwrap_or(0.0);
    assert!(
        close(periods[1].required_withdrawals, closing / 25.5),
        "{} vs {}",
        periods[1].required_withdrawals,
        closing / 25.5
    );
    // Every year: what the IRA paid out is at least what was required.
    for s in periods {
        let drawn = s.withdrawals.get("ira").copied().unwrap_or(0.0);
        assert!(drawn + 0.01 >= s.required_withdrawals, "{}: {drawn} < {}", s.tax_year, s.required_withdrawals);
    }
}

// ---- Roth conversions (us.md §5.4) -----------------------------------------------------------

#[test]
fn a_conversion_is_ordinary_income_and_adds_to_the_roth_basis() {
    // us.md §5.4 [S17 §408A(d)(3)(A)]: $20,000 converted is $20,000 of income; it then comes out of
    // the Roth IRA first, untaxed, even before 59½ (§4.4).
    let accts = [
        acct("ira", "ann", TRAD_IRA, 100_000.0, json!({})),
        acct("roth", "ann", ROTH_IRA, 0.0, json!({ "contribution_basis": 0.0 })),
        acct("brk", "ann", TAXABLE, 100_000.0, json!({})),
    ];
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
    let people = alive(&["ann"]);
    let mut state = r.initial_state();
    let parts = r.characterise_conversion(&ctx(2026, &people, &state), &accts[0].view(), &accts[1].view(), 20_000.0);
    let parts = parts.unwrap();
    assert!(close(amount(&parts, &Character::PensionTaxable), 20_000.0));
    r.apply(&mut state, &parts.effects);
    let roth = Acct { balance: 20_000.0, ..acct("roth", "ann", ROTH_IRA, 0.0, json!({ "contribution_basis": 0.0 })) };
    let out = r.characterise(&ctx(2027, &people, &state), &roth.view(), 20_000.0);
    assert!(close(amount(&out, &Character::TaxFree), 20_000.0), "{:?}", out.parts);
    // A brokerage account doesn't convert.
    assert!(r.characterise_conversion(&ctx(2026, &people, &state), &accts[2].view(), &accts[1].view(), 1.0).is_err());
}

#[test]
fn a_conversion_is_refused_between_two_people_and_from_a_closed_457b() {
    let accts = [
        acct("ira", "ann", TRAD_IRA, 100_000.0, json!({})),
        acct("g", "ann", GOV_457B, 100_000.0, json!({})),
        acct("roth", "bob", ROTH_IRA, 0.0, json!({})),
        acct("own", "ann", ROTH_IRA, 0.0, json!({})),
    ];
    let ann = Who { retires: (2040, 6), ..person("ann", (1981, 5, 1)) };
    let r = rules(&plan_of(vec![ann, person("bob", (1981, 5, 1))], &accts, joint()));
    let people = alive(&["ann", "bob"]);
    let state = r.initial_state();
    let c = ctx(2026, &people, &state);
    assert!(r.characterise_conversion(&c, &accts[0].view(), &accts[2].view(), 1.0).is_err());
    assert!(r.characterise_conversion(&c, &accts[1].view(), &accts[3].view(), 1.0).is_err());
    assert!(r.characterise_conversion(&c, &accts[0].view(), &accts[3].view(), 1.0).is_ok());
}

#[test]
fn a_conversion_never_makes_the_year_s_tax_fall() {
    // A relation: more ordinary income never lowers federal tax (us.md §3).
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &[], single()));
    let state = r.initial_state();
    let people = alive(&["ann"]);
    let mut last = 0.0;
    for step in 0..=40 {
        let mut income = earned(&[("ann", 60_000.0)]);
        let converted = f64::from(step) * 10_000.0;
        income.by_person.entry("ann".to_owned()).or_default().insert(Character::PensionTaxable, converted);
        let tax = r.tax(&ctx(2026, &people, &state), &income).total;
        assert!(tax >= last, "{converted}: {tax} < {last}");
        last = tax;
    }
}

#[test]
fn the_room_to_the_top_of_the_12_percent_band_is_found_through_the_tax() {
    // us.md §15.1, §3.2, §3.4: joint, $50,000 of pension income, both under 65. Taxable income is
    // 50,000 − 32,200 = 17,800; the 12% band ends at 100,800, so the room is 83,000.
    let r = rules(&plan_of(vec![person("ann", (1970, 5, 1)), person("bob", (1970, 5, 1))], &[], joint()));
    let state = r.initial_state();
    let people = alive(&["ann", "bob"]);
    let mut income = IncomeBreakdown::default();
    income.by_person.entry("ann".to_owned()).or_default().insert(Character::PensionTaxable, 50_000.0);
    let target = r.targets().iter().find(|t| t.id == "us.top_of_12").map(|t| t.id.clone()).unwrap();
    let room = r.target_room(&ctx(2026, &people, &state), &target, None, &income);
    assert!(close(room, 83_000.0), "{room}");
}

// ---- The HSA and the brokerage account (us.md §4.1, §4.2) -------------------------------------

#[test]
fn an_hsa_withdrawal_is_not_income() {
    // us.md §4.2, §9 Q9: every withdrawal is assumed to pay qualified medical costs.
    let accts = [acct("h", "ann", HSA, 10_000.0, json!({ "coverage": "family", "hdhp_coverage": true }))];
    let r = rules(&plan_of(vec![person("ann", (1981, 5, 1))], &accts, single()));
    let state = r.initial_state();
    let parts = r.characterise(&ctx(2026, &alive(&["ann"]), &state), &accts[0].view(), 4_000.0);
    assert!(close(amount(&parts, &Character::TaxFree), 4_000.0));
}

#[test]
fn an_hsa_that_is_paid_into_must_say_its_coverage() {
    // us.md §11.6: the limit depends on it.
    let accts = [acct("h", "ann", HSA, 1_000.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    let ok = UsPack::new().validate(&p, &figures());
    assert!(ok.iter().all(|i| i.code != "us.hsa_coverage_missing"), "{ok:?}");
    employer(&mut p, "h", EmployerRule { fixed_percent: 0.01, tiers: Vec::new() });
    let found = UsPack::new().validate(&p, &figures());
    for field in ["coverage", "hdhp_coverage"] {
        let path = format!("accounts[0].account.pack.{field}");
        assert!(found.iter().any(|i| i.code == "us.hsa_coverage_missing" && i.path == path), "{found:?}");
    }
}

#[test]
fn a_brokerage_account_pays_its_dividend_yield_as_dividends() {
    // us.md §4.1, §9 Q11: 2% of $100,000 is $2,000 of dividends in the year.
    let accts = [acct("brk", "ann", TAXABLE, 100_000.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    if let Some(a) = p.accounts.iter_mut().find(|a| a.account.id == "brk") {
        a.policy.pack = PackData(json!({ "dividend_yield": 0.02 }));
    }
    let r = rules(&p);
    let state = r.initial_state();
    let growth = Growth { rate: 0.05, amount: 5_000.0 };
    let parts = r.characterise_growth(&ctx(2026, &alive(&["ann"]), &state), &accts[0].view(), growth);
    assert!(close(amount(&parts, &Character::Dividends), 2_000.0), "{:?}", parts.parts);
}

// ---- At a death (us.md §6) -----------------------------------------------------------------------

#[test]
fn at_a_death_the_survivor_treats_each_account_as_their_own() {
    // us.md §6.2: traditional accounts become the survivor's traditional IRA, Roth accounts their
    // Roth IRA, an HSA stays an HSA, and a brokerage account's basis steps up to its value.
    let accts = [
        acct("k", "ann", TRAD_401K, 100_000.0, json!({ "prior_year_end_balance": 90_000.0 })),
        acct("r", "ann", ROTH_401K, 50_000.0, json!({ "contribution_basis": 20_000.0 })),
        acct("h", "ann", HSA, 10_000.0, json!({ "coverage": "family", "hdhp_coverage": true })),
        Acct { basis: Some(40_000.0), ..acct("b", "ann", TAXABLE, 70_000.0, json!({})) },
        acct("mine", "bob", TRAD_IRA, 10_000.0, json!({})),
    ];
    let r = rules(&plan_of(vec![person("ann", (1960, 5, 1)), person("bob", (1980, 5, 1))], &accts, joint()));
    let state = r.initial_state();
    let people = alive(&["ann", "bob"]);
    let views: Vec<AccountView> = accts.iter().map(Acct::view).collect();
    let changes = r.on_death(&ctx(2026, &people, &state), &"ann".to_owned(), &views);
    let to = |id: &str| {
        changes.accounts.iter().find(|(a, _)| a == id).map(|(_, s)| match s {
            Succession::Retitle { owner, kind, cost_basis, .. } => (owner.clone(), kind.clone(), *cost_basis),
            other => panic!("{id}: {other:?}"),
        })
    };
    assert_eq!(to("k"), Some(("bob".to_owned(), TRAD_IRA.to_owned(), None)));
    assert_eq!(to("r"), Some(("bob".to_owned(), ROTH_IRA.to_owned(), None)));
    assert_eq!(to("h"), Some(("bob".to_owned(), HSA.to_owned(), None)));
    assert_eq!(to("b"), Some(("bob".to_owned(), TAXABLE.to_owned(), Some(70_000.0))));
    assert_eq!(to("mine"), None, "the survivor's own account doesn't move");
    // Bob is 46: each retirement account is named, since he can't yet draw on it untaxed (§6.3).
    let named: Vec<&str> = changes
        .warnings
        .iter()
        .filter(|w| w.code == INHERITED_AS_OWN_UNDER_59_HALF)
        .filter_map(|w| w.account.as_deref())
        .collect();
    assert_eq!(named, ["k", "r"]);
    // He files single from the next tax year (§2.3).
    let mut after = state.clone();
    r.apply(&mut after, &changes.effects);
    assert_eq!(after.get::<UsState>().and_then(|s| s.single_from), Some(2027));
}

#[test]
fn an_inherited_roth_keeps_its_basis_under_its_new_kind() {
    // us.md §6.2: the Roth 401(k)'s basis is carried into the survivor's Roth IRA.
    let accts = [acct("r", "ann", ROTH_401K, 50_000.0, json!({ "contribution_basis": 20_000.0 }))];
    let r = rules(&plan_of(vec![person("ann", (1960, 5, 1)), person("bob", (1980, 5, 1))], &accts, joint()));
    let state = r.initial_state();
    let views: Vec<AccountView> = accts.iter().map(Acct::view).collect();
    let changes = r.on_death(&ctx(2026, &alive(&["ann", "bob"]), &state), &"ann".to_owned(), &views);
    let pack = changes.accounts.iter().find_map(|(_, s)| match s {
        Succession::Retitle { pack, .. } => Some(pack.0.clone()),
        _ => None,
    });
    assert_eq!(pack, Some(json!({ "contribution_basis": 20_000.0 })));
}

// ---- Review of #119 ---------------------------------------------------------------------------

/// Adds a recurring contribution with `rule` to account `id`, for the whole plan.
fn plan_rule(plan: &mut Plan, id: &str, rule: ContributionRule) {
    if let Some(a) = plan.accounts.iter_mut().find(|a| a.account.id == id) {
        let n = a.policy.contributions.len();
        a.policy.contributions.push(Contribution {
            id: format!("{id}-{n}"),
            name: format!("{id}-{n}"),
            rule,
            start: StreamBoundary::PlanStart,
            end: StreamBoundary::PlanEnd,
        });
    }
}

fn flat(amount: f64) -> ContributionRule {
    ContributionRule::FlatAmount { amount, growth: GrowthRule::None }
}

/// The maximum of each account in `accts`, as the core asks for them in 2026.
fn maxima(r: &UsRules, people: &[String], state: &PackState, income: &IncomeBreakdown, accts: &[Acct]) -> Vec<f64> {
    accts
        .iter()
        .map(|a| r.contribution_maximum(&ctx(2026, people, state), income, &a.view(), year(2026)).unwrap_or(-1.0))
        .collect()
}

#[test]
fn the_phase_out_rounds_its_reduction_down_so_the_limit_left_rounds_up() {
    // us.md §11.4 [S42 §219(g)(2)(C); S141 Worksheet 1-2 line 4]: single, an active participant by
    // the person fact, MAGI $86,123. Reduction: 7,500 × (86,123 − 81,000) / 10,000 = 3,842.25,
    // rounded down to 3,840, leaving 7,500 − 3,840 = 3,660.
    let accts = [acct("i", "ann", TRAD_IRA, 0.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    p.people[0].person.pack = PackData(json!({ "active_participant": true }));
    let r = rules(&p);
    let state = r.initial_state();
    let income = earned(&[("ann", 86_123.0)]);
    let out = contribute(&r, &alive(&["ann"]), &state, &income, &accts, &[request("i", 7_500.0, 0.0)]);
    assert!(close(out[0].cost_to_member, 3_660.0), "{}", out[0].cost_to_member);
    // Not an active participant, by the same fact: no phase-out.
    p.people[0].person.pack = PackData(json!({ "active_participant": false }));
    let r = rules(&p);
    let out = contribute(&r, &alive(&["ann"]), &state, &income, &accts, &[request("i", 7_500.0, 0.0)]);
    assert!(close(out[0].cost_to_member, 7_500.0), "{}", out[0].cost_to_member);
}

#[test]
fn an_ira_s_pack_maximum_nets_off_the_period_s_planned_deferrals() {
    // us.md §11.4, §11.8: single, $96,000 of pay, a planned $10,000 401(k) deferral, the IRA on
    // PackMaximum. MAGI 96,000 − 10,000 = 86,000, so the maximum is 3,750 (as in
    // `the_ira_deduction_phases_out_on_agi_net_of_the_year_s_deferrals`), which `contribute` accepts.
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({})), acct("i", "ann", TRAD_IRA, 0.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    plan_rule(&mut p, "k", flat(10_000.0));
    plan_rule(&mut p, "i", ContributionRule::PackMaximum);
    let r = rules(&p);
    let state = r.initial_state();
    let people = alive(&["ann"]);
    let income = earned(&[("ann", 96_000.0)]);
    let max = maxima(&r, &people, &state, &income, &accts[1..])[0];
    assert!(close(max, 3_750.0), "{max}");
    let out = contribute(&r, &people, &state, &income, &accts, &[request("k", 10_000.0, 0.0), request("i", max, 0.0)]);
    assert!(close(out[1].cost_to_member, max) && close(out[1].refused, 0.0), "{:?}", out[1].refused);
}

#[test]
fn pack_maximum_accounts_that_share_402g_take_its_room_in_plan_order() {
    // us.md §11.1, §11.5 [S39 §402(g)(3)(D)]: 45, $200,000 of pay. A 401(k) first takes all
    // 24,500, leaving nothing for the SIMPLE IRA. A SIMPLE IRA first takes its 17,000, leaving
    // 24,500 − 17,000 = 7,500 for the 401(k).
    for (first, second, expected) in
        [(TRAD_401K, SIMPLE_IRA, [24_500.0, 0.0]), (SIMPLE_IRA, TRAD_401K, [17_000.0, 7_500.0])]
    {
        let accts = [acct("a", "ann", first, 0.0, json!({})), acct("b", "ann", second, 0.0, json!({}))];
        let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
        plan_rule(&mut p, "a", ContributionRule::PackMaximum);
        plan_rule(&mut p, "b", ContributionRule::PackMaximum);
        let r = rules(&p);
        let state = r.initial_state();
        let people = alive(&["ann"]);
        let income = earned(&[("ann", 200_000.0)]);
        let max = maxima(&r, &people, &state, &income, &accts);
        assert!(close(max[0], expected[0]) && close(max[1], expected[1]), "{first} then {second}: {max:?}");
        let reqs = [request("a", max[0], 0.0), request("b", max[1], 0.0)];
        let out = contribute(&r, &people, &state, &income, &accts, &reqs);
        for res in &out {
            assert!(close(res.refused, 0.0), "{first} then {second}: {}", res.refused);
            assert!(res.warnings.is_empty(), "{first} then {second}: {:?}", res.warnings);
        }
    }
}

#[test]
fn spouses_hsas_on_pack_maximum_share_one_family_limit() {
    // us.md §11.6, §9 Q22: one $8,750 family limit for the household, 2026; both 45. Ann's HSA
    // comes first and takes it all; Bob's has nothing left, and nothing is credited over it.
    let facts = json!({ "coverage": "family", "hdhp_coverage": true });
    let accts = [acct("ha", "ann", HSA, 0.0, facts.clone()), acct("hb", "bob", HSA, 0.0, facts)];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1)), person("bob", (1981, 5, 1))], &accts, joint());
    plan_rule(&mut p, "ha", ContributionRule::PackMaximum);
    plan_rule(&mut p, "hb", ContributionRule::PackMaximum);
    let r = rules(&p);
    let state = r.initial_state();
    let people = alive(&["ann", "bob"]);
    let income = earned(&[("ann", 80_000.0), ("bob", 80_000.0)]);
    let max = maxima(&r, &people, &state, &income, &accts);
    assert!(close(max[0], 8_750.0) && close(max[1], 0.0), "{max:?}");
    let reqs = [request("ha", max[0], 0.0), request("hb", max[1], 0.0)];
    let out = contribute(&r, &people, &state, &income, &accts, &reqs);
    let paid: f64 = out.iter().map(|o| o.to_pot).sum();
    assert!(close(paid, 8_750.0), "{paid}");
    assert!(out.iter().all(|o| !warned(o, "us.hsa_limit")), "{out:?}");
}

#[test]
fn a_simple_ira_s_deferral_over_its_limit_is_credited_with_a_warning() {
    // us.md §11.5: $17,000 for 2026, $4,000 more at 52. us.md doesn't say to refuse the excess,
    // so it is credited and named: 45 asking 20,000 → 3,000 over; 52 → 20,000 − 21,000 < 0, none.
    for (birth, over) in [((1981, 5, 1), 3_000.0), ((1974, 5, 1), 0.0)] {
        let accts = [acct("s", "ann", SIMPLE_IRA, 0.0, json!({}))];
        let r = rules(&plan_of(vec![person("ann", birth)], &accts, single()));
        let state = r.initial_state();
        let out = contribute(
            &r,
            &alive(&["ann"]),
            &state,
            &earned(&[("ann", 100_000.0)]),
            &accts,
            &[request("s", 20_000.0, 0.0)],
        );
        assert!(close(out[0].to_pot, 20_000.0) && close(out[0].refused, 0.0), "born {birth:?}");
        let credited = out[0]
            .warnings
            .iter()
            .find(|w| w.code == "us.simple_deferral_limit")
            .and_then(|w| w.data["credited"].as_f64())
            .unwrap_or(0.0);
        assert!(close(credited, over), "born {birth:?}: {credited}");
    }
}

#[test]
fn a_sep_contribution_over_25_percent_of_pay_is_credited_with_a_warning() {
    // us.md §11.3 [S39 §402(h)(2)]: 25% of $100,000 is 25,000; the employer asks 30,000, within
    // §415(c)'s 72,000. us.md doesn't say to refuse, so 5,000 is credited and named.
    let accts = [acct("s", "ann", SEP_IRA, 0.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    employer(&mut p, "s", EmployerRule { fixed_percent: 0.3, tiers: Vec::new() });
    let r = rules(&p);
    let state = r.initial_state();
    let out = contribute(
        &r,
        &alive(&["ann"]),
        &state,
        &earned(&[("ann", 100_000.0)]),
        &accts,
        &[request("s", 0.0, 30_000.0)],
    );
    assert!(close(out[0].to_pot, 30_000.0) && close(out[0].refused, 0.0));
    let sep = out[0].warnings.iter().find(|w| w.code == "us.sep_limit").map(|w| w.data.clone());
    assert_eq!(sep, Some(json!({ "limit": 25_000.0, "credited": 5_000.0 })));
}

#[test]
fn a_457b_has_its_own_catch_up_beside_a_401k_s() {
    // us.md §11.1 [S40 §414(v)]: at 52, 24,500 + 8,000 = 32,500 in each plan, the catch-up
    // applying to each plan on its own.
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({})), acct("g", "ann", GOV_457B, 0.0, json!({}))];
    let r = rules(&plan_of(vec![person("ann", (1974, 5, 1))], &accts, single()));
    let state = r.initial_state();
    let reqs = [request("k", 40_000.0, 0.0), request("g", 40_000.0, 0.0)];
    let out = contribute(&r, &alive(&["ann"]), &state, &earned(&[("ann", 200_000.0)]), &accts, &reqs);
    assert!(close(out[0].cost_to_member, 32_500.0), "{}", out[0].cost_to_member);
    assert!(close(out[1].cost_to_member, 32_500.0), "{}", out[1].cost_to_member);
}

#[test]
fn the_pay_limit_reaches_a_simple_ira_s_non_elective_share_but_not_its_match() {
    // us.md §11.3 [S46 §408(p)(2)(B)(ii)]: $400,000 of pay, over the $360,000 limit. A 3% match on
    // a 10,000 deferral (2.5% of pay) is 2.5% × 400,000 = 10,000, not limited. A 2% non-elective
    // contribution counts 360,000: 2% × 360,000 = 7,200, not 8,000.
    let cases = [
        (
            EmployerRule { fixed_percent: 0.0, tiers: vec![MatchTier { employee_percent: 0.03, match_percent: 1.0 }] },
            10_000.0,
            10_000.0,
        ),
        (EmployerRule { fixed_percent: 0.02, tiers: Vec::new() }, 8_000.0, 7_200.0),
    ];
    for (rule, asked, accepted) in cases {
        let accts = [acct("s", "ann", SIMPLE_IRA, 0.0, json!({}))];
        let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
        employer(&mut p, "s", rule);
        let r = rules(&p);
        let state = r.initial_state();
        let out = contribute(
            &r,
            &alive(&["ann"]),
            &state,
            &earned(&[("ann", 400_000.0)]),
            &accts,
            &[request("s", 10_000.0, asked)],
        );
        let paid = out[0].to_pot - out[0].cost_to_member;
        assert!(close(paid, accepted), "asked {asked}: {paid}");
    }
}

fn run_warnings(p: &Plan) -> Vec<retirecraft_core::Warning> {
    rules(p).entitlement_streams().warnings
}

#[test]
fn a_stub_year_with_an_rmd_due_says_it_is_not_reduced_by_earlier_distributions() {
    // us.md §5.3, §9 Q12: the plan starts in July 2026; Ann (born 1953) has an RMD that year.
    let flag = |birth| {
        let accts = [acct("ira", "ann", TRAD_IRA, 100_000.0, json!({ "prior_year_end_balance": 100_000.0 }))];
        let mut p = plan_of(vec![person("ann", birth)], &accts, single());
        p.start = YearMonth { year: 2026, month: 7 };
        run_warnings(&p)
            .iter()
            .find(|w| w.code == "us.stub_year_prorated")
            .and_then(|w| w.data["rmd_not_reduced_by_distributions_to_date"].as_bool())
    };
    assert_eq!(flag((1953, 6, 15)), Some(true));
    assert_eq!(flag((1970, 6, 15)), Some(false));
}

#[test]
fn a_prior_balance_is_said_to_be_estimated_only_where_an_rmd_is_due() {
    // us.md §5.1, §9 Q13: still working at 73, the 401(k)'s RMD waits, so its missing 31 December
    // balance doesn't matter in the first year; the IRA's does.
    let accts = [acct("k", "ann", TRAD_401K, 100_000.0, json!({})), acct("ira", "ann", TRAD_IRA, 100_000.0, json!({}))];
    let who = Who { retires: (2028, 6), ..person("ann", (1953, 6, 15)) };
    let named: Vec<String> = run_warnings(&plan_of(vec![who], &accts, single()))
        .into_iter()
        .filter(|w| w.code == "us.rmd_prior_balance_estimated")
        .filter_map(|w| w.account)
        .collect();
    assert_eq!(named, ["ira"]);
}

// ---- Second review of #119 --------------------------------------------------------------------

#[test]
fn on_pack_maximum_an_amount_over_the_hsa_or_simple_limit_is_refused_not_credited() {
    // us.md §11.8: `PackMaximum` is as much as the law allows, so nothing is credited over a limit.
    // The HSA of `an_hsa_counts_only_the_months_before_medicare...`: room 2,700, 5,000 asked.
    let facts = json!({ "coverage": "self_only", "hdhp_coverage": true });
    let accts = [acct("h", "ann", HSA, 0.0, facts)];
    let mut p = plan_of(vec![person("ann", (1961, 7, 10))], &accts, single());
    plan_rule(&mut p, "h", ContributionRule::PackMaximum);
    let r = rules(&p);
    let state = r.initial_state();
    let out =
        contribute(&r, &alive(&["ann"]), &state, &earned(&[("ann", 50_000.0)]), &accts, &[request("h", 5_000.0, 0.0)]);
    assert!(close(out[0].to_pot, 2_700.0) && close(out[0].refused, 2_300.0), "{:?}", out[0].to_pot);
    let data = out[0].warnings.iter().find(|w| w.code == "us.hsa_limit").map(|w| w.data.clone());
    assert_eq!(data, Some(json!({ "room": 2_700.0, "outcome": "refused", "refused": 2_300.0 })));
    // A SIMPLE IRA at 45: 17,000, so 3,000 of 20,000 is refused.
    let accts = [acct("s", "ann", SIMPLE_IRA, 0.0, json!({}))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    plan_rule(&mut p, "s", ContributionRule::PackMaximum);
    let r = rules(&p);
    let out = contribute(
        &r,
        &alive(&["ann"]),
        &state,
        &earned(&[("ann", 100_000.0)]),
        &accts,
        &[request("s", 20_000.0, 0.0)],
    );
    assert!(close(out[0].to_pot, 17_000.0) && close(out[0].refused, 3_000.0));
    assert!(
        out[0].warnings.iter().any(|w| w.code == "us.simple_deferral_limit" && w.data["refused"] == json!(3_000.0))
    );
}

/// Appendix E case 14: a mortgage, a 401(k) and a SIMPLE IRA on `PackMaximum`, and $5,000 a year
/// more into the 401(k) from the month the mortgage is cleared. With `overpay`, an event clears
/// it early in January 2030, which only the core's run settles.
fn case_14(overpay: bool) -> Plan {
    use retirecraft_core::debt::{DebtObservation, Liability, LiabilityKind, RateStep, Repayment};
    use retirecraft_core::model::event::{Effect, Event, EventCategory, Overpayment};
    let accts = [
        acct("k", "ann", TRAD_401K, 0.0, json!({})),
        acct("s", "ann", SIMPLE_IRA, 0.0, json!({})),
        acct("h", "ann", HSA, 0.0, json!({ "coverage": "self_only", "hdhp_coverage": true })),
        acct("cash", "ann", SAVINGS, 500_000.0, json!({})),
    ];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    p.liabilities.push(Liability {
        id: "mortgage".to_owned(),
        name: "Mortgage".to_owned(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("ann".to_owned(), 1.0)],
        observations: vec![DebtObservation { as_of: YearMonth { year: 2026, month: 1 }, balance: 100_000.0 }],
        rate: vec![RateStep { from: YearMonth { year: 2026, month: 1 }, annual_rate: 0.05 }],
        repayment: Repayment::Term { ends: YearMonth { year: 2035, month: 1 } },
        secured_on: None,
    });
    plan_rule(&mut p, "k", ContributionRule::PackMaximum);
    plan_rule(&mut p, "s", ContributionRule::PackMaximum);
    plan_rule(&mut p, "h", flat(1_000.0));
    if let Some(a) = p.accounts.iter_mut().find(|a| a.account.id == "k") {
        a.policy.contributions.push(Contribution {
            id: "more".to_owned(),
            name: "More once the mortgage is paid".to_owned(),
            rule: flat(5_000.0),
            start: StreamBoundary::DebtCleared("mortgage".to_owned()),
            end: StreamBoundary::PlanEnd,
        });
    }
    // An event the pack can't follow on an account that shares no limit with the 401(k) or SIMPLE.
    let event = |id: &str, effects| Event {
        id: id.to_owned(),
        name: id.to_owned(),
        category: EventCategory::Debt,
        about: None,
        start: StreamBoundary::Date(YearMonth { year: 2030, month: 1 }),
        end: None,
        effects,
        note: String::new(),
    };
    p.events.push(event("pause", vec![Effect::ScaleContribution { account: "h".to_owned(), factor: 0.0 }]));
    if overpay {
        p.events.push(event(
            "clear",
            vec![Effect::Overpay {
                liability: "mortgage".to_owned(),
                amount: Overpayment::ClearInFull,
                from: Some("cash".to_owned()),
            }],
        ));
    }
    p
}

#[test]
fn a_debt_cleared_anchor_leaves_only_what_depends_on_it_unresolved() {
    let people = alive(&["ann"]);
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({})), acct("s", "ann", SIMPLE_IRA, 0.0, json!({}))];
    let income = earned(&[("ann", 200_000.0)]);
    let max_in = |p: &Plan, tax_year: i32| {
        let r = rules(p);
        let state = r.initial_state();
        accts
            .iter()
            .map(|a| r.contribution_maximum(&ctx(tax_year, &people, &state), &income, &a.view(), year(tax_year)))
            .collect::<Vec<_>>()
    };
    // Cleared early by an event: only the anchored $5,000 is unknown; the run says so with that
    // reason, and names nothing on the HSA, which shares no limit with either account.
    let early = case_14(true);
    let named: Vec<Value> = run_warnings(&early)
        .into_iter()
        .filter(|w| w.code == "us.pack_maximum_estimated")
        .flat_map(|w| w.data["others"].as_array().cloned().unwrap_or_default())
        .collect();
    assert!(!named.is_empty());
    assert!(named.iter().all(|o| *o == json!({ "account": "k", "reason": "debt_cleared_date_unknown" })), "{named:?}");
    // The estimate stays on: §402(g)'s 24,500 goes to the 401(k) first and leaves the SIMPLE none.
    let m = max_in(&early, 2026);
    assert_eq!(m, [Some(24_500.0), Some(0.0)], "{m:?}");

    // Cleared on schedule in 2035: the month is known, so nothing is named, and from 2036 the
    // 401(k)'s maximum is $5,000 less than the same plan's without the extra contribution.
    let on_time = case_14(false);
    assert!(run_warnings(&on_time).iter().all(|w| w.code != "us.pack_maximum_estimated"));
    let mut without = on_time.clone();
    if let Some(a) = without.accounts.iter_mut().find(|a| a.account.id == "k") {
        a.policy.contributions.retain(|c| c.id != "more");
    }
    let (with, base) = (max_in(&on_time, 2036), max_in(&without, 2036));
    assert!(close(with[0].unwrap_or(0.0), base[0].unwrap_or(0.0) - 5_000.0), "{with:?} {base:?}");
    assert_eq!(max_in(&on_time, 2030), max_in(&without, 2030));
}

#[test]
fn an_hsa_s_maximum_leaves_room_for_its_match() {
    // Scenario A, us.md §11.6: self-only, $4,400; the employer matches 100% of the first 2% of
    // $100,000 of pay, up to 2,000. The member's m and its match fill the limit:
    // m + min(m, 2,000) = 4,400, so m = 2,400 and the match is 2,000.
    let accts = [acct("h", "ann", HSA, 0.0, json!({ "coverage": "self_only", "hdhp_coverage": true }))];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
    plan_rule(&mut p, "h", ContributionRule::PackMaximum);
    employer(
        &mut p,
        "h",
        EmployerRule { fixed_percent: 0.0, tiers: vec![MatchTier { employee_percent: 0.02, match_percent: 1.0 }] },
    );
    let r = rules(&p);
    let state = r.initial_state();
    let people = alive(&["ann"]);
    let income = earned(&[("ann", 100_000.0)]);
    let max = maxima(&r, &people, &state, &income, &accts)[0];
    assert!(close(max, 2_400.0), "{max}");
    let out = contribute(&r, &people, &state, &income, &accts, &[request("h", max, 2_000.0)]);
    assert!(close(out[0].to_pot, 4_400.0) && close(out[0].refused, 0.0), "{}", out[0].to_pot);
    assert!(!warned(&out[0], "us.hsa_limit"));
}

#[test]
fn an_hsa_s_maximum_leaves_room_for_a_spouse_s_employer_money_under_the_family_limit() {
    // Scenario B, us.md §11.6, §9 Q22: one $8,750 family limit. Bob's employer pays 2% of his
    // $80,000 = 1,600 into his HSA, so Ann's maximum is 8,750 − 1,600 = 7,150.
    let facts = json!({ "coverage": "family", "hdhp_coverage": true });
    let accts = [acct("ha", "ann", HSA, 0.0, facts.clone()), acct("hb", "bob", HSA, 0.0, facts)];
    let mut p = plan_of(vec![person("ann", (1981, 5, 1)), person("bob", (1981, 5, 1))], &accts, joint());
    plan_rule(&mut p, "ha", ContributionRule::PackMaximum);
    employer(&mut p, "hb", EmployerRule { fixed_percent: 0.02, tiers: Vec::new() });
    let r = rules(&p);
    let state = r.initial_state();
    let people = alive(&["ann", "bob"]);
    let income = earned(&[("ann", 80_000.0), ("bob", 80_000.0)]);
    let max = maxima(&r, &people, &state, &income, &accts[..1])[0];
    assert!(close(max, 7_150.0), "{max}");
    let out = contribute(&r, &people, &state, &income, &accts, &[request("ha", max, 0.0), request("hb", 0.0, 1_600.0)]);
    let paid: f64 = out.iter().map(|o| o.to_pot).sum();
    assert!(close(paid, 8_750.0), "{paid}");
    assert!(out.iter().all(|o| !warned(o, "us.hsa_limit")), "{out:?}");
}

#[test]
fn a_retired_spouse_is_not_an_active_participant_so_the_spouse_range_applies() {
    // us.md §11.4 [S42 §219(g)(1), (g)(5)]: joint. Ann works and defers $10,000 into a 401(k) of
    // $150,000 of pay; Bob retired in 2020 and said yes, which holds only while he works. MAGI
    // 150,000 − 10,000 = 140,000 is below the spouse-of-a-participant range (242,000–252,000), so
    // his $7,500 is deductible in full. In the joint participant range (129,000–149,000) it would
    // have been 7,500 − 4,120 = 3,380.
    let accts = [acct("k", "ann", TRAD_401K, 0.0, json!({})), acct("i", "bob", TRAD_IRA, 0.0, json!({}))];
    let bob = Who { retires: (2020, 1), ..person("bob", (1981, 5, 1)) };
    let mut p = plan_of(vec![person("ann", (1981, 5, 1)), bob], &accts, joint());
    p.people[1].person.pack = PackData(json!({ "active_participant": true }));
    let r = rules(&p);
    let state = r.initial_state();
    let reqs = [request("k", 10_000.0, 0.0), request("i", 7_500.0, 0.0)];
    let out = contribute(&r, &alive(&["ann", "bob"]), &state, &earned(&[("ann", 150_000.0)]), &accts, &reqs);
    assert!(close(out[1].cost_to_member, 7_500.0), "{}", out[1].cost_to_member);
}

#[test]
fn end_period_tests_the_ira_with_the_same_active_participants_as_contribute() {
    use retirecraft_juris_us::rules::{ACTIVE_PARTICIPANT_OVERRIDDEN, IRA_LIMIT_AFTER_WITHDRAWALS};
    // us.md §11.4, §9 Q21. (a) Ann says no, but defers $10,000 into a 401(k) of $96,000 of pay:
    // the plan money wins, so the IRA gets 3,750, with a warning naming the override.
    // (b) Ann says yes, has no plan money and $86,123 of pay: 3,660. (c) Unset, and her only
    // plan money is a 457(b) deferral of $10,000 from $96,123: not active, so 7,500.
    let cases: [(Value, &str, f64, f64, bool); 3] = [
        (json!({ "active_participant": false }), TRAD_401K, 96_000.0, 3_750.0, true),
        (json!({ "active_participant": true }), "", 86_123.0, 3_660.0, false),
        (json!({}), GOV_457B, 96_123.0, 7_500.0, false),
    ];
    for (fact, plan_kind, pay, accepted, overridden) in cases {
        let mut accts = vec![acct("i", "ann", TRAD_IRA, 0.0, json!({}))];
        let mut reqs = vec![request("i", 7_500.0, 0.0)];
        if !plan_kind.is_empty() {
            accts.push(acct("k", "ann", plan_kind, 0.0, json!({})));
            reqs.push(request("k", 10_000.0, 0.0));
        }
        let mut p = plan_of(vec![person("ann", (1981, 5, 1))], &accts, single());
        p.people[0].person.pack = PackData(fact.clone());
        let r = rules(&p);
        let mut state = r.initial_state();
        let people = alive(&["ann"]);
        let income = earned(&[("ann", pay)]);
        let out = contribute(&r, &people, &state, &income, &accts, &reqs);
        assert!(close(out[0].cost_to_member, accepted), "{fact}: {}", out[0].cost_to_member);
        assert_eq!(out.iter().any(|o| warned(o, ACTIVE_PARTICIPANT_OVERRIDDEN)), overridden, "{fact}");
        for o in &out {
            r.apply(&mut state, &o.effects);
        }
        let views: Vec<AccountView> = accts.iter().map(Acct::view).collect();
        let end = r.end_period(&ctx(2026, &people, &state), &views, &income);
        assert!(end.warnings.iter().all(|w| w.code != IRA_LIMIT_AFTER_WITHDRAWALS), "{fact}: {:?}", end.warnings);
    }
}
