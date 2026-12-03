//! #66: an early Roth withdrawal splits into its basis, which is not income, and its earnings,
//! which carry their own character so the additional tax (#80) falls on that part only (us.md
//! §4.4, §8 U1). The account stays open: the access hook doesn't penalise the gross.

use retirecraft_core::drawdown::{DrawdownStrategy, ProportionalDrawdown};
use retirecraft_core::model::account::Role;
use retirecraft_core::solve::{DrawAccount, Settlement};
use retirecraft_core::{
    Access, AccountView, Character, ContributionRequest, IncomeBreakdown, IncomeParts, PackData, Rules, YearMonth,
};
use retirecraft_juris_us::kinds::{ROTH_401K, ROTH_IRA};
use retirecraft_juris_us::rules::{EARLY_DISTRIBUTION, ROTH_BASIS_UNKNOWN, UsState};
use serde_json::{Value, json};

use crate::support::{Who, account, ctx, household, person, plan, rules, single};

fn early() -> Character {
    Character::Other(EARLY_DISTRIBUTION.to_owned())
}

fn amount(parts: &IncomeParts, character: &Character) -> f64 {
    parts.parts.iter().filter(|(_, c, _)| c == character).map(|(_, _, a)| a).sum()
}

fn total(parts: &IncomeParts) -> f64 {
    parts.parts.iter().map(|(_, _, a)| a).sum()
}

struct Case {
    rules: retirecraft_juris_us::UsRules,
    kind: String,
    pack: PackData,
}

/// One Roth account of `kind` owned by `who`, with `facts`.
fn case(who: Who, kind: &str, facts: Value) -> Case {
    let accounts = vec![account("roth", who.id, kind, "TaxFreeWrapper", 50_000.0, facts.clone())];
    let plan = plan(&household(&[who], Some("ca"), accounts, single()));
    Case { rules: rules(&plan), kind: kind.to_owned(), pack: PackData(facts) }
}

impl Case {
    fn view<'a>(&'a self, id: &'a String, owner: &'a String) -> AccountView<'a> {
        AccountView {
            id,
            owner,
            kind: &self.kind,
            role: Role::TaxFreeWrapper,
            balance: 50_000.0,
            cost_basis: None,
            pack: &self.pack,
        }
    }
}

#[test]
fn before_59_and_a_half_the_basis_comes_out_untaxed_and_only_the_earnings_are_early() {
    let c = case(person("ann", (1980, 6, 15)), ROTH_IRA, json!({ "contribution_basis": 10_000.0 }));
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    let mut state = c.rules.initial_state();

    // More than the basis: the basis is tax-free, the rest is the early part, and nothing is lost.
    let first = c.rules.characterise(&ctx(2026, &alive, &state), &c.view(&id, &owner), 15_000.0);
    assert_eq!(amount(&first, &Character::TaxFree), 10_000.0);
    assert!(amount(&first, &early()) > 0.0);
    assert_eq!(total(&first), 15_000.0);
    assert_eq!(amount(&first, &Character::PensionTaxable), 0.0, "the early part is not plain pension income");

    // The basis used is an effect: once applied, a second withdrawal is all early.
    c.rules.apply(&mut state, &first.effects);
    let second = c.rules.characterise(&ctx(2026, &alive, &state), &c.view(&id, &owner), 3_000.0);
    assert_eq!(amount(&second, &early()), 3_000.0);

    // The account is not penalised on the gross: the access hook leaves it open (#66).
    assert_eq!(c.rules.access(&ctx(2026, &alive, &state), &c.view(&id, &owner)), Access::Open);
}

#[test]
fn a_withdrawal_inside_the_basis_has_no_early_part() {
    let c = case(person("ann", (1980, 6, 15)), ROTH_IRA, json!({ "contribution_basis": 10_000.0 }));
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    let state = c.rules.initial_state();
    let parts = c.rules.characterise(&ctx(2026, &alive, &state), &c.view(&id, &owner), 4_000.0);
    assert_eq!(amount(&parts, &early()), 0.0);
    assert_eq!(amount(&parts, &Character::TaxFree), 4_000.0);
}

/// The Roth basis left after the solver draws `need` from one Roth account holding `basis`,
/// starting from `first_guess`.
fn basis_left_after(need: f64, basis: f64, first_guess: f64) -> (f64, f64) {
    let c = case(person("ann", (1980, 6, 15)), ROTH_IRA, json!({ "contribution_basis": basis }));
    let alive = ["ann".to_owned()];
    let state = c.rules.initial_state();
    let base = IncomeBreakdown::default();
    let settlement = Settlement {
        rules: &c.rules,
        ctx: ctx(2026, &alive, &state),
        base: &base,
        floor_factor: 1.0,
        first_guess: Some(first_guess),
    };
    let mut accounts = vec![DrawAccount {
        id: "roth".to_owned(),
        owner: "ann".to_owned(),
        kind: c.kind.clone(),
        role: Role::TaxFreeWrapper,
        balance: 50_000.0,
        cost_basis: None,
        pack: c.pack.clone(),
        access: Access::Open,
    }];
    let w = ProportionalDrawdown.withdraw(&settlement, need, &mut accounts);
    let drawn = w.gross_by_account.get("roth").copied().unwrap_or(0.0);
    let left = w.state.get::<UsState>().and_then(|s| s.roth_basis.get("roth")).copied().unwrap();
    (left, drawn)
}

#[test]
fn the_basis_left_after_a_period_is_the_basis_less_what_was_drawn_from_it_whatever_the_first_guess() {
    // The solver tries several grosses; only the final trial's basis-used effect may stand.
    let basis = 10_000.0;
    for need in [6_000.0, 15_000.0] {
        let (low, drawn_low) = basis_left_after(need, basis, 1.0);
        let (high, drawn_high) = basis_left_after(need, basis, 40_000.0);
        assert_eq!(low, high, "need {need}: the same basis left from either guess");
        assert_eq!(drawn_low, drawn_high, "need {need}");
        assert!(drawn_low >= need, "need {need}: drawn {drawn_low}");
        assert_eq!(low, basis - drawn_low.min(basis), "need {need}");
    }
}

#[test]
fn the_member_s_own_roth_contributions_add_to_the_basis_and_the_employer_s_do_not() {
    // us.md §4.4 [S17 §408A(d)(4)(B)]: contributions come out first, untaxed.
    let c = case(person("ann", (1980, 6, 15)), ROTH_IRA, json!({ "contribution_basis": 1_000.0 }));
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    let mut state = c.rules.initial_state();
    let months = (YearMonth { year: 2026, month: 1 }, YearMonth { year: 2026, month: 12 });
    let request = ContributionRequest { account: id.clone(), employee: 4_000.0, employer: 2_000.0, months };
    // Pay to contribute from (us.md §11.4 [S42 §219(b)(1)]), well under the Roth IRA phase-out.
    let mut earned = IncomeBreakdown::default();
    earned.by_person.entry(owner.clone()).or_default().insert(Character::Earnings, 50_000.0);
    let results = c.rules.contribute(&ctx(2026, &alive, &state), &earned, &[c.view(&id, &owner)], &[request]);
    for r in &results {
        c.rules.apply(&mut state, &r.effects);
    }
    // A withdrawal of the old basis and the new contribution together is all untaxed.
    let parts = c.rules.characterise(&ctx(2027, &alive, &state), &c.view(&id, &owner), 5_000.0);
    assert_eq!(amount(&parts, &Character::TaxFree), 5_000.0);
    // The employer's share isn't the member's basis: a dollar more is early.
    let parts = c.rules.characterise(&ctx(2027, &alive, &state), &c.view(&id, &owner), 5_001.0);
    assert!(amount(&parts, &early()) > 0.0);
}

#[test]
fn from_59_and_a_half_a_roth_withdrawal_is_not_income() {
    let c = case(person("ann", (1960, 6, 15)), ROTH_IRA, json!({ "contribution_basis": 10_000.0 }));
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    let state = c.rules.initial_state();
    let parts = c.rules.characterise(&ctx(2026, &alive, &state), &c.view(&id, &owner), 30_000.0);
    assert_eq!(amount(&parts, &Character::TaxFree), 30_000.0);
}

#[test]
fn the_rule_of_55_makes_a_roth_401k_s_early_earnings_income_without_the_early_character() {
    // us.md §4.3, §4.4: separation from service in or after the year of turning 55 lifts the 10%
    // from a plan account, not from an IRA. Ann was born in 1970 and retires at 56, in 2026.
    let retired = Who { retires: (2026, 3), ..person("ann", (1970, 6, 15)) };
    let working = Who { retires: (2040, 3), ..person("ann", (1970, 6, 15)) };
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    for (who, kind, lifted) in [(retired, ROTH_401K, true), (working, ROTH_401K, false)] {
        let c = case(who, kind, json!({ "contribution_basis": 1_000.0 }));
        let state = c.rules.initial_state();
        let parts = c.rules.characterise(&ctx(2027, &alive, &state), &c.view(&id, &owner), 5_000.0);
        assert_eq!(amount(&parts, &early()) == 0.0, lifted, "{kind}");
        assert_eq!(amount(&parts, &Character::PensionTaxable) > 0.0, lifted, "{kind}");
    }
    let c = case(
        Who { retires: (2026, 3), ..person("ann", (1970, 6, 15)) },
        ROTH_IRA,
        json!({ "contribution_basis": 1_000.0 }),
    );
    let state = c.rules.initial_state();
    let parts = c.rules.characterise(&ctx(2027, &alive, &state), &c.view(&id, &owner), 5_000.0);
    assert!(amount(&parts, &early()) > 0.0, "the Rule of 55 doesn't reach an IRA");
}

#[test]
fn with_no_basis_entered_an_early_withdrawal_is_all_earnings_and_the_pack_says_so() {
    let c = case(person("ann", (1980, 6, 15)), ROTH_IRA, json!({}));
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    let state = c.rules.initial_state();
    let parts = c.rules.characterise(&ctx(2026, &alive, &state), &c.view(&id, &owner), 2_000.0);
    assert_eq!(amount(&parts, &early()), 2_000.0);
    assert!(parts.warnings.iter().any(|w| w.code == ROTH_BASIS_UNKNOWN));
}

/// Whether an early-age withdrawal from `kind` in `tax_year` is free of the early character.
fn opens_in(who: Who, kind: &str, tax_year: i32) -> bool {
    let c = case(who, kind, json!({ "contribution_basis": 0.0 }));
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    let state = c.rules.initial_state();
    let parts = c.rules.characterise(&ctx(tax_year, &alive, &state), &c.view(&id, &owner), 1_000.0);
    amount(&parts, &early()) == 0.0
}

#[test]
fn access_opens_from_the_first_period_that_starts_on_or_after_its_date() {
    // The ruling for both packs: a period is open only if open for the whole of it, so an opening
    // takes effect from the first period starting on or after its date, never earlier.
    use crate::support::milestone_month;
    // 59½ in January 2026 (born 1 July 1966) and in July 2026 (born 15 December 1966).
    for birth in [(1966, 7, 1), (1966, 12, 15)] {
        let who = || person("ann", birth);
        let opens = milestone_month(&who(), "us.age_59_half");
        for tax_year in 2024..=2028 {
            let starts = YearMonth { year: tax_year, month: 1 };
            assert_eq!(opens_in(who(), ROTH_IRA, tax_year), starts >= opens, "born {birth:?}, {tax_year}");
        }
    }
    // The Rule of 55 from the month after retirement: retiring in December 2025 (January 2026)
    // and in June 2026 (July 2026). Ann turns 55 in 2025.
    for retires in [(2025, 12), (2026, 6)] {
        let who = || Who { retires, ..person("ann", (1970, 3, 15)) };
        let opens = YearMonth { year: retires.0, month: retires.1 }.add_months(1);
        for tax_year in 2025..=2028 {
            let starts = YearMonth { year: tax_year, month: 1 };
            assert_eq!(opens_in(who(), ROTH_401K, tax_year), starts >= opens, "retired {retires:?}, {tax_year}");
        }
    }
}

#[test]
fn a_property_sale_never_gives_a_loss_and_says_so_when_it_has_no_basis() {
    // us.md §13.2, §13.3, §9 Q25.
    use retirecraft_core::{PropertySale, PropertyUse};
    use retirecraft_juris_us::rules::PROPERTY_BASIS_UNKNOWN;
    let c = case(person("ann", (1960, 6, 15)), ROTH_IRA, json!({}));
    let alive = ["ann".to_owned()];
    let state = c.rules.initial_state();
    let sale = |cost_basis| PropertySale {
        property: "cabin".to_owned(),
        usage: PropertyUse::Other,
        owners: vec![("ann".to_owned(), 1.0)],
        share: 1.0,
        proceeds: 200_000.0,
        costs: 10_000.0,
        cost_basis,
        pack: PackData::default(),
    };
    let loss = c.rules.property_sale(&ctx(2026, &alive, &state), &sale(Some(300_000.0)));
    assert!(loss.parts.iter().all(|(_, _, a)| *a >= 0.0), "{:?}", loss.parts);
    assert!(loss.warnings.is_empty());
    let unknown = c.rules.property_sale(&ctx(2026, &alive, &state), &sale(None));
    assert!(unknown.warnings.iter().any(|w| w.code == PROPERTY_BASIS_UNKNOWN));
}
