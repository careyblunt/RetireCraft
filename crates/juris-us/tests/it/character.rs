//! #66: an early Roth withdrawal splits into its basis, which is not income, and its earnings,
//! which carry their own character so the additional tax (#80) falls on that part only (us.md
//! §4.4, §8 U1). The account stays open: the access hook doesn't penalise the gross.

use retirecraft_core::model::account::Role;
use retirecraft_core::{Access, AccountView, Character, IncomeParts, PackData, Rules};
use retirecraft_juris_us::kinds::{ROTH_401K, ROTH_IRA};
use retirecraft_juris_us::rules::{EARLY_DISTRIBUTION, ROTH_BASIS_UNKNOWN};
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

#[test]
fn characterising_leaves_the_state_as_it_was_so_a_solver_trial_leaves_no_trace() {
    let c = case(person("ann", (1980, 6, 15)), ROTH_IRA, json!({ "contribution_basis": 10_000.0 }));
    let (id, owner) = ("roth".to_owned(), "ann".to_owned());
    let alive = [owner.clone()];
    let state = c.rules.initial_state();
    let once = c.rules.characterise(&ctx(2026, &alive, &state), &c.view(&id, &owner), 12_000.0);
    let again = c.rules.characterise(&ctx(2026, &alive, &state), &c.view(&id, &owner), 12_000.0);
    assert_eq!(once.parts, again.parts);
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
