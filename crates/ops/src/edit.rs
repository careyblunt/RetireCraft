//! The first write operations (docs/07 §9.2): people, dependants, accounts and entitlements of a household. Each
//! takes the household's id, checks its arguments, and changes the household through [`Session::edit`], which
//! journals the change for undo and redo (§9.1).
//!
//! `add_*` and `update_*` take the whole item as it is stored (§5.2, §5.5, §5.8); `update_*` replaces the item with the
//! same id. `remove_*` is destructive (§9.4, R12) and takes what refers to the item with it (§5.2): without `confirm`
//! it only previews, listing each change, and with `confirm: true` it makes them in one journalled edit
//! ([`crate::cascade`]). An account or an entitlement owned by a person being removed is not taken with them: the
//! removal is refused (`invalid_plan`).
//!
//! The pack's checks of an item's `pack` fields (R2) run when the item is written, as part of [`Session::edit`].

use retirecraft_core::YearMonth;
use retirecraft_core::model::account::{Account, AccountPolicy, Observation, ObservationSource, Role};
use retirecraft_core::model::assumptions::AssumptionSource;
use retirecraft_core::model::dependant::Dependant;
use retirecraft_core::model::household::{Entitlement, EntitlementPolicy, Household, PersonPolicy};
use retirecraft_core::model::person::Person;
use retirecraft_core::{EntitlementSpec, FieldSet, Jurisdiction, KindSpec};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::cascade::{self, Change, Target};
use crate::error::OpError;
use crate::packs;
use crate::project::RunControl;
use crate::session::{Figures, Session};
use crate::warning::OpWarning;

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

pub(crate) fn parse<T: DeserializeOwned>(args: Value) -> Result<T, OpError> {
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
    /// The policy to give the account in every scenario (`add_account` only).
    #[serde(default)]
    policy: Option<AccountPolicy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutEntitlement {
    household: String,
    entitlement: Entitlement,
    /// The decisions to give the entitlement in every scenario (`add_entitlement` only).
    #[serde(default)]
    policy: Option<EntitlementPolicy>,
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
/// The household's pack: `None` for one this build does not have, whose checks are left to `project` as before.
///
/// # Errors
/// `pack_refused` for a pack the build has but refused (#428).
fn pack_of(h: &Household) -> Result<Option<&'static dyn Jurisdiction>, OpError> {
    match packs::find(&h.jurisdiction.pack) {
        Ok(found) => Ok(Some(found)),
        Err(OpError::UnknownPack(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

pub(crate) fn add<T>(list: &mut Vec<T>, item: T, id_of: impl Fn(&T) -> &str, what: &str) -> Result<(), OpError> {
    if list.iter().any(|x| id_of(x) == id_of(&item)) {
        return Err(OpError::BadArgs(format!("there is already a {what} with the id {:?}", id_of(&item))));
    }
    list.push(item);
    Ok(())
}

pub(crate) fn replace<T>(list: &mut [T], item: T, id_of: impl Fn(&T) -> &str, what: &str) -> Result<(), OpError> {
    match list.iter_mut().find(|x| id_of(x) == id_of(&item)) {
        Some(slot) => {
            *slot = item;
            Ok(())
        }
        None => Err(OpError::BadArgs(format!("there is no {what} with the id {:?}", id_of(&item)))),
    }
}

/// A removal, or the preview of one (§9.4): without `confirm: true` nothing is changed and the result lists what the
/// removal would change; with it, `change` is made as one journalled edit. `change` removes the item and what refers to
/// it, and says what it changed besides.
pub(crate) fn remove_or_preview(
    session: &Session,
    op: &'static str,
    household: &str,
    (what, id): (&str, &str),
    confirm: bool,
    change: impl FnOnce(&mut Household, &Figures<'_>) -> Result<Vec<Change>, OpError>,
) -> Result<Value, OpError> {
    if confirm {
        let edited = session.edit_with(op, household, change)?;
        return Ok(crate::warning::with_warnings(json!({ "id": id, "changes": edited.result }), edited.warnings));
    }
    let edited = session.preview(household, change)?;
    Ok(crate::warning::with_warnings(
        json!({
            "preview": true,
            "remove": { "kind": what, "id": id },
            "changes": edited.result,
            "next": "Nothing was changed. Ask the user, then call again with `confirm: true`; it can be undone with `undo`.",
        }),
        edited.warnings,
    ))
}

pub(crate) fn remove_target(
    session: &Session,
    op: &'static str,
    args: Value,
    kind: fn(String) -> Target,
) -> Result<Value, OpError> {
    let args: Remove = parse(args)?;
    let target = kind(args.id.clone());
    remove_or_preview(session, op, &args.household, (target.what(), &args.id), args.confirm, |h, figs| {
        let dates = cascade::Dates::from(h, figs.get());
        cascade::remove(h, target, &dates)
    })
}

pub(crate) fn added(id: &str, warnings: Vec<OpWarning>) -> Value {
    crate::warning::with_warnings(json!({ "id": id }), warnings)
}

// ---- people ----

/// `add_person`.
pub fn add_person(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutPerson { household, person, policy } = parse(args)?;
    let id = person.id.clone();
    let edited = session.edit(ADD_PERSON, &household, |h| {
        add(&mut h.people, person, |p| &p.id, "person")?;
        if !h.scenarios.is_empty() {
            let policy = policy.ok_or_else(|| {
                OpError::BadArgs(
                    "the household has scenarios, which need the new person's retirement month and life expectancy: \
                     pass `policy`"
                        .to_owned(),
                )
            })?;
            // A second person makes a couple, whose plans need the survivor expense factor. A plan that holds the
            // one-person value (1, the user's own, or nothing) never used it, so it starts at the pack's cited default,
            // or not entered when the pack has none (#431), as a couple's first plan does. A share the user entered
            // otherwise, such as one kept from before a person was removed, stays with its source.
            let couple = (h.people.len() == 2).then(|| crate::describe::cited_survivor(&h.jurisdiction.pack));
            for scenario in &mut h.scenarios {
                scenario.people.insert(id.clone(), policy.clone());
                let a = &scenario.assumptions;
                let one_person = match a.survivor_expense_factor {
                    None => true,
                    Some(v) => v == 1.0 && a.sources.survivor_expense_factor == AssumptionSource::Entered,
                };
                if let (Some(cited), true) = (&couple, one_person) {
                    let a = &mut scenario.assumptions;
                    (a.survivor_expense_factor, a.sources.survivor_expense_factor) = match cited {
                        Some((value, source)) => (Some(*value), source.clone()),
                        None => (None, AssumptionSource::NotEntered),
                    };
                }
            }
        }
        Ok(())
    })?;
    Ok(added(&id, edited.warnings))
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
    let edited = session.edit(UPDATE_PERSON, &household, |h| replace(&mut h.people, person, |p| &p.id, "person"))?;
    Ok(added(&id, edited.warnings))
}

/// `remove_person`.
pub fn remove_person(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    remove_target(session, REMOVE_PERSON, args, Target::Person)
}

// ---- dependants ----

/// `add_dependant`.
pub fn add_dependant(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutDependant { household, dependant } = parse(args)?;
    let id = dependant.id.clone();
    let edited = session.edit(ADD_DEPENDANT, &household, |h| {
        reject_pack_data(h, &dependant)?;
        add(&mut h.dependants, dependant, |d| &d.id, "dependant")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `update_dependant`.
pub fn update_dependant(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutDependant { household, dependant } = parse(args)?;
    let id = dependant.id.clone();
    let edited = session.edit(UPDATE_DEPENDANT, &household, |h| {
        reject_pack_data(h, &dependant)?;
        replace(&mut h.dependants, dependant, |d| &d.id, "dependant")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `remove_dependant`.
pub fn remove_dependant(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    remove_target(session, REMOVE_DEPENDANT, args, Target::Dependant)
}

/// A dependant carries no pack data at 1.0, and a pack rejects any (§5.8, R2).
fn reject_pack_data(h: &Household, dependant: &Dependant) -> Result<(), OpError> {
    let empty = dependant.pack.0.as_object().is_some_and(|m| m.is_empty());
    if pack_of(h)?.is_some() && !empty {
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
    if let Some(pack) = pack_of(h)? {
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
    let PutAccount { household, mut account, policy } = parse(args)?;
    let id = account.id.clone();
    let edited = session.edit(ADD_ACCOUNT, &household, |h| {
        check_account(h, &mut account)?;
        for scenario in &mut h.scenarios {
            // With no `policy` the scenario gets an empty one, and the pack refuses a required field it lacks.
            scenario.accounts.entry(id.clone()).or_insert_with(|| policy.clone().unwrap_or_default());
        }
        add(&mut h.accounts, account, |a| &a.id, "account")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `update_account`.
pub fn update_account(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutAccount { household, mut account, policy } = parse(args)?;
    if policy.is_some() {
        return Err(OpError::BadArgs(
            "`policy` is for `add_account`; a scenario's policy is changed with `set_policy`".to_owned(),
        ));
    }
    let id = account.id.clone();
    let edited = session.edit(UPDATE_ACCOUNT, &household, |h| {
        check_account(h, &mut account)?;
        replace(&mut h.accounts, account, |a| &a.id, "account")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `remove_account`.
pub fn remove_account(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    remove_target(session, REMOVE_ACCOUNT, args, Target::Account)
}

// ---- entitlements ----

fn check_entitlement(h: &Household, entitlement: &Entitlement) -> Result<(), OpError> {
    if !h.people.iter().any(|p| p.id == entitlement.owner) {
        return Err(OpError::BadArgs(format!("the owner {:?} is not a person of this household", entitlement.owner)));
    }
    if let Some(pack) = pack_of(h)?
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
    let PutEntitlement { household, entitlement, policy } = parse(args)?;
    let id = entitlement.id.clone();
    let edited = session.edit(ADD_ENTITLEMENT, &household, |h| {
        check_entitlement(h, &entitlement)?;
        for scenario in &mut h.scenarios {
            // With no `policy` the scenario gets an empty one, and the pack refuses a required field it lacks.
            scenario.entitlements.insert(id.clone(), policy.clone().unwrap_or_default());
        }
        add(&mut h.entitlements, entitlement, |e| &e.id, "entitlement")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `update_entitlement`.
pub fn update_entitlement(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutEntitlement { household, entitlement, policy } = parse(args)?;
    if policy.is_some() {
        return Err(OpError::BadArgs(
            "`policy` is for `add_entitlement`; a scenario's policy is changed with `set_policy`".to_owned(),
        ));
    }
    let id = entitlement.id.clone();
    let edited = session.edit(UPDATE_ENTITLEMENT, &household, |h| {
        check_entitlement(h, &entitlement)?;
        replace(&mut h.entitlements, entitlement, |e| &e.id, "entitlement")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `remove_entitlement`.
pub fn remove_entitlement(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    remove_target(session, REMOVE_ENTITLEMENT, args, Target::Entitlement)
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

/// `list_kinds`: the account and entitlement kinds of the household's pack, with their field schemas, the fields of a
/// property's `pack` (§9.2, #104) and the fields of a person's `pack` (#203).
pub fn list_kinds(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OnlyHousehold { household } = parse(args)?;
    let h = session.household(&household)?;
    let pack = packs::find(&h.jurisdiction.pack)?;
    // A field the household is out of region for is not asked (#626); its `regions` still say where it applies.
    let regions = h.regions();
    let in_regions = |set: &FieldSet| set.in_regions(&regions);
    let account_kinds: Vec<KindSpec> = pack
        .kinds()
        .iter()
        .map(|k| KindSpec { fields: in_regions(&k.fields), policy_fields: in_regions(&k.policy_fields), ..k.clone() })
        .collect();
    let entitlement_kinds: Vec<EntitlementSpec> = pack
        .entitlement_kinds()
        .iter()
        .map(|k| EntitlementSpec {
            fields: in_regions(&k.fields),
            policy_fields: in_regions(&k.policy_fields),
            ..k.clone()
        })
        .collect();
    let property_fields = in_regions(&FieldSet { fields: pack.property_schema() }).fields;
    Ok(json!({
        "pack": pack.id(),
        "role_names": crate::describe::role_names_json(pack),
        "annuity_tax_free_share": pack.annuity_tax_free_share(),
        "account_kinds": account_kinds,
        "entitlement_kinds": entitlement_kinds,
        "property_fields": property_fields,
        "person_fields": in_regions(pack.person_fields()),
    }))
}

/// `record_balance`: one observation on an account; an observation of the same month is replaced.
pub fn record_balance(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let a: RecordBalance = parse(args)?;
    let edited = session.edit(RECORD_BALANCE, &a.household, |h| {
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
    Ok(crate::warning::with_warnings(json!({ "account": a.account, "as_of": a.as_of }), edited.warnings))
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

pub(crate) fn put(key: &str, what: &str, extra: Option<(&str, Value)>) -> Value {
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

pub(crate) fn remove_schema(what: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["household", "id"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "id": {"type": "string", "description": format!("The {what}'s id.")},
            "confirm": {
                "type": "boolean",
                "description": "Leave out to preview: nothing is changed and the result lists everything the removal would change. Pass true to remove, after asking the user. Destructive; it can be undone with `undo` until the session ends."
            }
        }
    })
}

/// The schema of `add_person`.
pub fn add_person_schema() -> Value {
    put(
        "person",
        "The person as stored: id, name, birth (year, month, day) and pack (the pack's facts about them, as `list_kinds` gives them in `person_fields`; checked by the pack once the household has a scenario, §9.2 Pack fields).",
        Some((
            "policy",
            json!({"type": "object", "description": "The retirement month and life expectancy age the person gets in every scenario. Required when the household has scenarios."}),
        )),
    )
}
/// The schema of `update_person`.
pub fn update_person_schema() -> Value {
    put(
        "person",
        "The person as stored, replacing the one with the same id: id, name, birth and pack (the pack's facts about them, as `list_kinds` gives them in `person_fields`; checked by the pack once the household has a scenario, §9.2 Pack fields).",
        None,
    )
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
        Some((
            "policy",
            json!({"type": "object", "description": "The account's policy in every scenario, whole, as stored: `contributions` and `one_time` (lists, which may be empty), `employer` (which may be null) and `pack`, which holds the kind's policy fields, as `list_kinds` gives them in `policy_fields`, such as `access_method` for a UK workplace pension. A policy with only `pack` is refused for the missing parts. Leave out and the scenarios get an empty policy, and a pack that needs a policy field refuses the add, naming it."}),
        )),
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
    put(
        "entitlement",
        "The entitlement as stored: id, owner (a person's id), name, kind (the pack's) and pack.",
        Some((
            "policy",
            json!({"type": "object", "description": "The entitlement's decisions in every scenario, as stored: `pack` holds the kind's decision fields, such as `uprating` for a UK State Pension. Leave out and the scenarios get none, and a pack that needs a decision field refuses the add, naming it."}),
        )),
    )
}
/// The schema of `update_entitlement`.
pub fn update_entitlement_schema() -> Value {
    put("entitlement", "The entitlement as stored, replacing the one with the same id.", None)
}
/// The schema of `remove_entitlement`.
pub fn remove_entitlement_schema() -> Value {
    remove_schema("entitlement")
}
