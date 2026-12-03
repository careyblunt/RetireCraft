//! The first write operations (docs/07 §9.2): people, dependants, accounts and entitlements of a household. Each
//! takes the household's id, checks its arguments, and changes the household through [`Session::edit`], which
//! journals the change for undo and redo (§9.1).
//!
//! `add_*` and `update_*` take the whole item as it is stored (§5.2, §5.5, §5.8); `update_*` replaces the item with the
//! same id. `remove_*` is destructive (§9.4, R12): it needs `confirm: true`, and it takes the item's scenario policies
//! with it so no scenario is left unable to project (§5.2). An item that something else still refers to, such as a
//! stream or an event of a person being removed, is not removed: the error lists each reference (`invalid_plan`).
//!
//! What these checks do not do yet: the pack's checks of an item's `pack` fields (R2) run when the plan is projected,
//! not when the item is written; and removal does not rewrite streams, events or drawdown stacks that refer to the
//! item (§5.2's cascade).

use retirecraft_core::Jurisdiction;
use retirecraft_core::YearMonth;
use retirecraft_core::model::account::{Account, AccountPolicy, Observation, ObservationSource, Role};
use retirecraft_core::model::dependant::Dependant;
use retirecraft_core::model::household::{Entitlement, EntitlementPolicy, Household, PersonPolicy};
use retirecraft_core::model::person::Person;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::OpError;
use crate::packs::pack;
use crate::project::RunControl;
use crate::session::Session;

/// `add_person`.
pub const ADD_PERSON: &str = "add_person";
/// `update_person`.
pub const UPDATE_PERSON: &str = "update_person";
/// `remove_person`.
pub const REMOVE_PERSON: &str = "remove_person";
/// `add_dependant`.
pub const ADD_DEPENDANT: &str = "add_dependant";
/// `update_dependant`.
pub const UPDATE_DEPENDANT: &str = "update_dependant";
/// `remove_dependant`.
pub const REMOVE_DEPENDANT: &str = "remove_dependant";
/// `add_account`.
pub const ADD_ACCOUNT: &str = "add_account";
/// `update_account`.
pub const UPDATE_ACCOUNT: &str = "update_account";
/// `remove_account`.
pub const REMOVE_ACCOUNT: &str = "remove_account";
/// `add_entitlement`.
pub const ADD_ENTITLEMENT: &str = "add_entitlement";
/// `update_entitlement`.
pub const UPDATE_ENTITLEMENT: &str = "update_entitlement";
/// `list_kinds`.
pub const LIST_KINDS: &str = "list_kinds";
/// `record_balance`.
pub const RECORD_BALANCE: &str = "record_balance";
/// `list_balances`.
pub const LIST_BALANCES: &str = "list_balances";
/// `remove_entitlement`.
pub const REMOVE_ENTITLEMENT: &str = "remove_entitlement";

fn parse<T: DeserializeOwned>(args: Value) -> Result<T, OpError> {
    serde_json::from_value(args).map_err(|e| OpError::BadArgs(e.to_string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutPerson {
    household: String,
    person: Person,
    /// The retirement month and life expectancy to give the person in every scenario (`add_person` only).
    #[serde(default)]
    policy: Option<PersonPolicy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutDependant {
    household: String,
    dependant: Dependant,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutAccount {
    household: String,
    account: Account,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutEntitlement {
    household: String,
    entitlement: Entitlement,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    household: String,
    id: String,
    #[serde(default)]
    confirm: bool,
}

/// The pack a household plans under, when this build has it. An unknown pack is not an error here: a household can be
/// edited without its pack, and `project` reports the pack.
fn pack_of(h: &Household) -> Option<&'static dyn Jurisdiction> {
    pack(&h.jurisdiction.pack)
}

fn add<T>(list: &mut Vec<T>, item: T, id_of: impl Fn(&T) -> &str, what: &str) -> Result<(), OpError> {
    if list.iter().any(|x| id_of(x) == id_of(&item)) {
        return Err(OpError::BadArgs(format!("there is already a {what} with the id {:?}", id_of(&item))));
    }
    list.push(item);
    Ok(())
}

fn replace<T>(list: &mut [T], item: T, id_of: impl Fn(&T) -> &str, what: &str) -> Result<(), OpError> {
    match list.iter_mut().find(|x| id_of(x) == id_of(&item)) {
        Some(slot) => {
            *slot = item;
            Ok(())
        }
        None => Err(OpError::BadArgs(format!("there is no {what} with the id {:?}", id_of(&item)))),
    }
}

fn take<T>(list: &mut Vec<T>, id: &str, id_of: impl Fn(&T) -> &str, what: &str) -> Result<(), OpError> {
    match list.iter().position(|x| id_of(x) == id) {
        Some(at) => {
            list.remove(at);
            Ok(())
        }
        None => Err(OpError::BadArgs(format!("there is no {what} with the id {id:?}"))),
    }
}

fn confirmed(args: &Remove, what: &str) -> Result<(), OpError> {
    if args.confirm {
        Ok(())
    } else {
        Err(OpError::BadArgs(format!(
            "removing a {what} is destructive: ask the user, then pass `confirm: true` (it can be undone with `undo`)"
        )))
    }
}

fn added(id: &str) -> Value {
    json!({ "id": id })
}

// ---- people ----

/// `add_person`.
pub fn add_person(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutPerson { household, person, policy } = parse(args)?;
    let id = person.id.clone();
    session.edit(ADD_PERSON, &household, |h| {
        add(&mut h.people, person, |p| &p.id, "person")?;
        if !h.scenarios.is_empty() {
            let policy = policy.ok_or_else(|| {
                OpError::BadArgs(
                    "the household has scenarios, which need the new person's retirement month and life expectancy: \
                     pass `policy`"
                        .to_owned(),
                )
            })?;
            for scenario in &mut h.scenarios {
                scenario.people.insert(id.clone(), policy.clone());
            }
        }
        Ok(())
    })?;
    Ok(added(&id))
}

/// `update_person`.
pub fn update_person(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutPerson { household, person, policy } = parse(args)?;
    if policy.is_some() {
        return Err(OpError::BadArgs(
            "`policy` is for `add_person`; a scenario's policy is changed with `set_policy`".to_owned(),
        ));
    }
    let id = person.id.clone();
    session.edit(UPDATE_PERSON, &household, |h| replace(&mut h.people, person, |p| &p.id, "person"))?;
    Ok(added(&id))
}

/// `remove_person`.
pub fn remove_person(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let args: Remove = parse(args)?;
    confirmed(&args, "person")?;
    session.edit(REMOVE_PERSON, &args.household, |h| {
        take(&mut h.people, &args.id, |p| &p.id, "person")?;
        for scenario in &mut h.scenarios {
            scenario.people.remove(&args.id);
        }
        Ok(())
    })?;
    Ok(added(&args.id))
}

// ---- dependants ----

/// `add_dependant`.
pub fn add_dependant(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutDependant { household, dependant } = parse(args)?;
    let id = dependant.id.clone();
    session.edit(ADD_DEPENDANT, &household, |h| {
        reject_pack_data(h, &dependant)?;
        add(&mut h.dependants, dependant, |d| &d.id, "dependant")
    })?;
    Ok(added(&id))
}

/// `update_dependant`.
pub fn update_dependant(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutDependant { household, dependant } = parse(args)?;
    let id = dependant.id.clone();
    session.edit(UPDATE_DEPENDANT, &household, |h| {
        reject_pack_data(h, &dependant)?;
        replace(&mut h.dependants, dependant, |d| &d.id, "dependant")
    })?;
    Ok(added(&id))
}

/// `remove_dependant`.
pub fn remove_dependant(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let args: Remove = parse(args)?;
    confirmed(&args, "dependant")?;
    session.edit(REMOVE_DEPENDANT, &args.household, |h| take(&mut h.dependants, &args.id, |d| &d.id, "dependant"))?;
    Ok(added(&args.id))
}

/// A dependant carries no pack data at 1.0, and a pack rejects any (§5.8, R2).
fn reject_pack_data(h: &Household, dependant: &Dependant) -> Result<(), OpError> {
    let empty = dependant.pack.0.as_object().is_some_and(|m| m.is_empty());
    if pack_of(h).is_some() && !empty {
        return Err(OpError::BadArgs("a dependant has no pack fields at 1.0, so `pack` must be empty".to_owned()));
    }
    Ok(())
}

// ---- accounts ----

/// Checks the owner and the kind, and sets the role from the kind: the pack derives it (§5.2).
fn check_account(h: &Household, account: &mut Account) -> Result<(), OpError> {
    if !h.people.iter().any(|p| p.id == account.owner) {
        return Err(OpError::BadArgs(format!("the owner {:?} is not a person of this household", account.owner)));
    }
    if let Some(pack) = pack_of(h) {
        let spec = pack.kinds().iter().find(|k| k.id == account.kind).ok_or_else(|| {
            let known: Vec<&str> = pack.kinds().iter().map(|k| k.id.as_str()).collect();
            OpError::BadArgs(format!(
                "the pack has no account kind {:?}; its kinds are: {}",
                account.kind,
                known.join(", ")
            ))
        })?;
        account.role = spec.role;
    }
    Ok(())
}

/// `add_account`.
pub fn add_account(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutAccount { household, mut account } = parse(args)?;
    let id = account.id.clone();
    session.edit(ADD_ACCOUNT, &household, |h| {
        check_account(h, &mut account)?;
        for scenario in &mut h.scenarios {
            scenario.accounts.entry(id.clone()).or_insert_with(AccountPolicy::default);
        }
        add(&mut h.accounts, account, |a| &a.id, "account")
    })?;
    Ok(added(&id))
}

/// `update_account`.
pub fn update_account(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutAccount { household, mut account } = parse(args)?;
    let id = account.id.clone();
    session.edit(UPDATE_ACCOUNT, &household, |h| {
        check_account(h, &mut account)?;
        replace(&mut h.accounts, account, |a| &a.id, "account")
    })?;
    Ok(added(&id))
}

/// `remove_account`.
pub fn remove_account(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let args: Remove = parse(args)?;
    confirmed(&args, "account")?;
    session.edit(REMOVE_ACCOUNT, &args.household, |h| {
        take(&mut h.accounts, &args.id, |a| &a.id, "account")?;
        for scenario in &mut h.scenarios {
            scenario.accounts.remove(&args.id);
        }
        Ok(())
    })?;
    Ok(added(&args.id))
}

// ---- entitlements ----

fn check_entitlement(h: &Household, entitlement: &Entitlement) -> Result<(), OpError> {
    if !h.people.iter().any(|p| p.id == entitlement.owner) {
        return Err(OpError::BadArgs(format!("the owner {:?} is not a person of this household", entitlement.owner)));
    }
    if let Some(pack) = pack_of(h)
        && !pack.entitlement_kinds().iter().any(|k| k.id == entitlement.kind)
    {
        let known: Vec<&str> = pack.entitlement_kinds().iter().map(|k| k.id.as_str()).collect();
        return Err(OpError::BadArgs(format!(
            "the pack has no entitlement kind {:?}; its kinds are: {}",
            entitlement.kind,
            known.join(", ")
        )));
    }
    Ok(())
}

/// `add_entitlement`.
pub fn add_entitlement(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutEntitlement { household, entitlement } = parse(args)?;
    let id = entitlement.id.clone();
    session.edit(ADD_ENTITLEMENT, &household, |h| {
        check_entitlement(h, &entitlement)?;
        for scenario in &mut h.scenarios {
            scenario.entitlements.entry(id.clone()).or_insert_with(EntitlementPolicy::default);
        }
        add(&mut h.entitlements, entitlement, |e| &e.id, "entitlement")
    })?;
    Ok(added(&id))
}

/// `update_entitlement`.
pub fn update_entitlement(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutEntitlement { household, entitlement } = parse(args)?;
    let id = entitlement.id.clone();
    session.edit(UPDATE_ENTITLEMENT, &household, |h| {
        check_entitlement(h, &entitlement)?;
        replace(&mut h.entitlements, entitlement, |e| &e.id, "entitlement")
    })?;
    Ok(added(&id))
}

/// `remove_entitlement`.
pub fn remove_entitlement(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let args: Remove = parse(args)?;
    confirmed(&args, "entitlement")?;
    session.edit(REMOVE_ENTITLEMENT, &args.household, |h| {
        take(&mut h.entitlements, &args.id, |e| &e.id, "entitlement")?;
        for scenario in &mut h.scenarios {
            scenario.entitlements.remove(&args.id);
        }
        Ok(())
    })?;
    Ok(added(&args.id))
}

// ---- kinds and balances ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OnlyHousehold {
    household: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordBalance {
    household: String,
    account: String,
    as_of: YearMonth,
    balance: f64,
    #[serde(default)]
    cost_basis: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListBalances {
    household: String,
    #[serde(default)]
    account: Option<String>,
}

/// `list_kinds`: the account and entitlement kinds of the household's pack, with their field schemas (§9.2).
pub fn list_kinds(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OnlyHousehold { household } = parse(args)?;
    let h = session.household(&household)?;
    let pack = pack_of(&h).ok_or_else(|| OpError::UnknownPack(h.jurisdiction.pack.clone()))?;
    Ok(json!({
        "pack": pack.id(),
        "account_kinds": pack.kinds(),
        "entitlement_kinds": pack.entitlement_kinds(),
    }))
}

/// `record_balance`: one observation on an account; an observation of the same month is replaced.
pub fn record_balance(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let a: RecordBalance = parse(args)?;
    session.edit(RECORD_BALANCE, &a.household, |h| {
        let account = h
            .accounts
            .iter_mut()
            .find(|x| x.id == a.account)
            .ok_or_else(|| OpError::BadArgs(format!("there is no account with the id {:?}", a.account)))?;
        // Only an account whose role has a cost basis takes one (§5.2).
        if a.cost_basis.is_some() && account.role != Role::Taxable {
            return Err(OpError::BadArgs(format!(
                "the account {:?} has no cost basis: its role is {:?}",
                a.account, account.role
            )));
        }
        let observation = Observation {
            as_of: a.as_of,
            balance: a.balance,
            cost_basis: a.cost_basis,
            source: ObservationSource::Manual,
        };
        match account.observations.iter_mut().find(|o| o.as_of == a.as_of) {
            Some(slot) => *slot = observation,
            None => account.observations.push(observation),
        }
        Ok(())
    })?;
    Ok(json!({ "account": a.account, "as_of": a.as_of }))
}

/// `list_balances`: the observations of one account, or of every account, oldest first.
pub fn list_balances(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let a: ListBalances = parse(args)?;
    let h = session.household(&a.household)?;
    if let Some(id) = &a.account
        && !h.accounts.iter().any(|x| &x.id == id)
    {
        return Err(OpError::BadArgs(format!("there is no account with the id {id:?}")));
    }
    let mut rows = Vec::new();
    for account in h.accounts.iter().filter(|x| a.account.as_ref().is_none_or(|id| &x.id == id)) {
        let mut observations = account.observations.clone();
        observations.sort_by_key(|o| o.as_of);
        for o in observations {
            rows.push(
                json!({ "account": account.id, "as_of": o.as_of, "balance": o.balance, "cost_basis": o.cost_basis }),
            );
        }
    }
    Ok(json!({ "currency": h.currency, "balances": rows }))
}

/// The schema of `list_kinds`.
pub fn list_kinds_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["household"],
        "properties": {"household": {"type": "string", "description": "The household's id; its pack's kinds are listed."}}
    })
}
/// The schema of `record_balance`.
pub fn record_balance_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["household", "account", "as_of", "balance"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "account": {"type": "string", "description": "The account's id."},
            "as_of": {"type": "object", "description": "The month the balance describes: {year, month}."},
            "balance": {"type": "number", "description": "The balance, in the household's currency."},
            "cost_basis": {"type": "number", "description": "The cost basis, for an account whose role has one."}
        }
    })
}
/// The schema of `list_balances`.
pub fn list_balances_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["household"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "account": {"type": "string", "description": "One account's id; every account when left out."}
        }
    })
}

// ---- schemas ----

fn put(key: &str, what: &str, extra: Option<(&str, Value)>) -> Value {
    let mut properties = json!({
        "household": {"type": "string", "description": "The household's id."},
    });
    if let Some(map) = properties.as_object_mut() {
        map.insert(key.to_owned(), json!({"type": "object", "description": what}));
        if let Some((name, schema)) = extra {
            map.insert(name.to_owned(), schema);
        }
    }
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["household", key],
        "properties": properties,
    })
}

fn remove_schema(what: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["household", "id", "confirm"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "id": {"type": "string", "description": format!("The {what}'s id.")},
            "confirm": {
                "const": true,
                "description": "Must be true. Destructive: ask the user first. It can be undone with `undo` until the session ends."
            }
        }
    })
}

/// The schema of `add_person`.
pub fn add_person_schema() -> Value {
    put(
        "person",
        "The person as stored: id, name, birth (year, month, day) and pack.",
        Some((
            "policy",
            json!({"type": "object", "description": "The retirement month and life expectancy age the person gets in every scenario. Required when the household has scenarios."}),
        )),
    )
}
/// The schema of `update_person`.
pub fn update_person_schema() -> Value {
    put("person", "The person as stored, replacing the one with the same id.", None)
}
/// The schema of `remove_person`.
pub fn remove_person_schema() -> Value {
    remove_schema("person")
}
/// The schema of `add_dependant`.
pub fn add_dependant_schema() -> Value {
    put(
        "dependant",
        "The dependant as stored: id, name, birth, relationship (Child, Parent or Other) and an empty pack.",
        None,
    )
}
/// The schema of `update_dependant`.
pub fn update_dependant_schema() -> Value {
    put("dependant", "The dependant as stored, replacing the one with the same id.", None)
}
/// The schema of `remove_dependant`.
pub fn remove_dependant_schema() -> Value {
    remove_schema("dependant")
}
/// The schema of `add_account`.
pub fn add_account_schema() -> Value {
    put(
        "account",
        "The account as stored: id, owner (a person's id), name, kind (the pack's), role (set from the kind), fee, allocation, observations and pack.",
        None,
    )
}
/// The schema of `update_account`.
pub fn update_account_schema() -> Value {
    put("account", "The account as stored, replacing the one with the same id.", None)
}
/// The schema of `remove_account`.
pub fn remove_account_schema() -> Value {
    remove_schema("account")
}
/// The schema of `add_entitlement`.
pub fn add_entitlement_schema() -> Value {
    put("entitlement", "The entitlement as stored: id, owner (a person's id), name, kind (the pack's) and pack.", None)
}
/// The schema of `update_entitlement`.
pub fn update_entitlement_schema() -> Value {
    put("entitlement", "The entitlement as stored, replacing the one with the same id.", None)
}
/// The schema of `remove_entitlement`.
pub fn remove_entitlement_schema() -> Value {
    remove_schema("entitlement")
}
