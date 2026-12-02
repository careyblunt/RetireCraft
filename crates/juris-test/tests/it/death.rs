//! `on_death`: every account of the deceased is listed and retitled to the survivor (docs/07
//! §6.1 pack test).

use std::collections::BTreeSet;

use retirecraft_core::model::account::Role;
use retirecraft_core::{AccountView, Jurisdiction, PackData, Succession};
use retirecraft_flat::FlatPack;

use crate::fixture::{ctx, people, rules_at};

struct Held {
    id: String,
    owner: String,
    kind: String,
    role: Role,
    pack: PackData,
}

fn held(id: &str, owner: &str, kind: &str, role: Role) -> Held {
    Held { id: id.to_owned(), owner: owner.to_owned(), kind: kind.to_owned(), role, pack: PackData::default() }
}

fn views(held: &[Held]) -> Vec<AccountView<'_>> {
    held.iter()
        .map(|h| AccountView {
            id: &h.id,
            owner: &h.owner,
            kind: &h.kind,
            role: h.role,
            balance: 1_000.0,
            cost_basis: Some(400.0),
            pack: &h.pack,
        })
        .collect()
}

/// One account of every kind the pack offers.
fn every_kind_for(owner: &str) -> Vec<Held> {
    FlatPack::new()
        .kinds()
        .iter()
        .enumerate()
        .map(|(i, spec)| held(&format!("{owner}-{i}"), owner, &spec.id, spec.role))
        .collect()
}

#[test]
fn every_account_of_the_deceased_is_listed_and_none_of_the_survivors() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let mut all = every_kind_for("a");
    all.extend(every_kind_for("b"));
    all.push(held("a-second-cash", "a", "flat.cash", Role::Cash));
    let accts = views(&all);
    let change = rules.on_death(&ctx(&state, &alive, 1.0), &"a".to_owned(), &accts);

    let listed: BTreeSet<&str> = change.accounts.iter().map(|(id, _)| id.as_str()).collect();
    let owned: BTreeSet<&str> = all.iter().filter(|h| h.owner == "a").map(|h| h.id.as_str()).collect();
    assert_eq!(listed, owned);
    assert_eq!(listed.len(), change.accounts.len(), "no account is listed twice");

    for (id, succession) in &change.accounts {
        let Succession::Retitle { owner, kind, pack, .. } = succession else { panic!("{id} is not retitled") };
        assert_eq!(owner, "b");
        let before = all.iter().find(|h| h.id == *id).expect("a listed account exists");
        assert_eq!(kind, &before.kind, "{id} keeps its kind");
        assert_eq!(pack, &before.pack);
    }
    assert!(change.effects.is_none());
}

#[test]
fn the_survivor_is_the_other_person_whichever_dies() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let all = vec![held("x", "b", "flat.cash", Role::Cash)];
    let change = rules.on_death(&ctx(&state, &alive, 1.0), &"b".to_owned(), &views(&all));
    let [(_, Succession::Retitle { owner, .. })] = change.accounts.as_slice() else { panic!("one retitled account") };
    assert_eq!(owner, "a");
}

#[test]
fn a_person_with_no_accounts_changes_nothing() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let all = every_kind_for("b");
    let change = rules.on_death(&ctx(&state, &alive, 1.0), &"a".to_owned(), &views(&all));
    assert!(change.accounts.is_empty());
}

#[test]
fn with_no_one_left_to_inherit_the_pack_says_so_rather_than_dropping_accounts_silently() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let all = every_kind_for("a");
    let change = rules.on_death(&ctx(&state, &alive, 1.0), &"a".to_owned(), &views(&all));
    assert!(change.accounts.is_empty());
    assert!(!change.warnings.is_empty());
}
