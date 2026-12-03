//! Debts and property (docs/07 §5.7, §9.2): facts of the household, written as whole items like accounts. An
//! observation records a balance or a value for a month; one already recorded for that month is replaced.

use retirecraft_core::YearMonth;
use retirecraft_core::debt::{DebtObservation, Liability};
use retirecraft_core::property::{Property, ValueObservation};
use serde::Deserialize;
use serde_json::Value;

use crate::cascade::Target;
use crate::edit::{add, added, parse, replace};
use crate::error::OpError;
use crate::project::RunControl;
use crate::session::Session;

/// `add_liability`.
pub const ADD_LIABILITY: &str = "add_liability";
/// `update_liability`.
pub const UPDATE_LIABILITY: &str = "update_liability";
/// `remove_liability`.
pub const REMOVE_LIABILITY: &str = "remove_liability";
/// `record_debt_balance`.
pub const RECORD_DEBT_BALANCE: &str = "record_debt_balance";
/// `add_property`.
pub const ADD_PROPERTY: &str = "add_property";
/// `update_property`.
pub const UPDATE_PROPERTY: &str = "update_property";
/// `remove_property`.
pub const REMOVE_PROPERTY: &str = "remove_property";
/// `record_property_value`.
pub const RECORD_PROPERTY_VALUE: &str = "record_property_value";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutLiability {
    household: String,
    liability: Liability,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutProperty {
    household: String,
    property: Property,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordDebt {
    household: String,
    liability: String,
    as_of: YearMonth,
    balance: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordValue {
    household: String,
    property: String,
    as_of: YearMonth,
    value: f64,
}

/// `add_liability`.
pub fn add_liability(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutLiability { household, liability } = parse(args)?;
    let id = liability.id.clone();
    let edited = session.edit(ADD_LIABILITY, &household, |h| add(&mut h.liabilities, liability, |l| &l.id, "debt"))?;
    Ok(added(&id, edited.warnings))
}

/// `update_liability`.
pub fn update_liability(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutLiability { household, liability } = parse(args)?;
    let id = liability.id.clone();
    let edited =
        session.edit(UPDATE_LIABILITY, &household, |h| replace(&mut h.liabilities, liability, |l| &l.id, "debt"))?;
    Ok(added(&id, edited.warnings))
}

/// `remove_liability`.
pub fn remove_liability(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    crate::edit::remove_target(session, REMOVE_LIABILITY, args, Target::Liability)
}

/// `record_debt_balance`.
pub fn record_debt_balance(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let a: RecordDebt = parse(args)?;
    let edited = session.edit(RECORD_DEBT_BALANCE, &a.household, |h| {
        let debt = h
            .liabilities
            .iter_mut()
            .find(|l| l.id == a.liability)
            .ok_or_else(|| OpError::BadArgs(format!("there is no debt with the id {:?}", a.liability)))?;
        let observation = DebtObservation { as_of: a.as_of, balance: a.balance };
        match debt.observations.iter_mut().find(|o| o.as_of == a.as_of) {
            Some(slot) => *slot = observation,
            None => debt.observations.push(observation),
        }
        Ok(())
    })?;
    Ok(added(&a.liability, edited.warnings))
}

/// `add_property`.
pub fn add_property(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutProperty { household, property } = parse(args)?;
    let id = property.id.clone();
    let edited = session.edit(ADD_PROPERTY, &household, |h| add(&mut h.properties, property, |p| &p.id, "property"))?;
    Ok(added(&id, edited.warnings))
}

/// `update_property`.
pub fn update_property(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutProperty { household, property } = parse(args)?;
    let id = property.id.clone();
    let edited =
        session.edit(UPDATE_PROPERTY, &household, |h| replace(&mut h.properties, property, |p| &p.id, "property"))?;
    Ok(added(&id, edited.warnings))
}

/// `remove_property`.
pub fn remove_property(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    crate::edit::remove_target(session, REMOVE_PROPERTY, args, Target::Property)
}

/// `record_property_value`.
pub fn record_property_value(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let a: RecordValue = parse(args)?;
    let edited = session.edit(RECORD_PROPERTY_VALUE, &a.household, |h| {
        let property = h
            .properties
            .iter_mut()
            .find(|p| p.id == a.property)
            .ok_or_else(|| OpError::BadArgs(format!("there is no property with the id {:?}", a.property)))?;
        let observation = ValueObservation { as_of: a.as_of, value: a.value };
        match property.observations.iter_mut().find(|o| o.as_of == a.as_of) {
            Some(slot) => *slot = observation,
            None => property.observations.push(observation),
        }
        Ok(())
    })?;
    Ok(added(&a.property, edited.warnings))
}

// ---- schemas ----

fn put(key: &str, what: &str) -> Value {
    crate::edit::put(key, what, None)
}

/// The schema of `add_liability`.
pub fn add_liability_schema() -> Value {
    put(
        "liability",
        "The debt as stored: id, name, kind (Mortgage, Loan or Other), owners (person id and share, summing to 1), balance observations, rate steps, repayment and the property it is secured on.",
    )
}
/// The schema of `update_liability`.
pub fn update_liability_schema() -> Value {
    put("liability", "The debt as stored, replacing the one with the same id.")
}
/// The schema of `remove_liability`.
pub fn remove_liability_schema() -> Value {
    crate::edit::remove_schema("debt")
}
/// The schema of `record_debt_balance`.
pub fn record_debt_balance_schema() -> Value {
    serde_json::json!({
        "type": "object", "additionalProperties": false, "required": ["household", "liability", "as_of", "balance"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "liability": {"type": "string", "description": "The debt's id."},
            "as_of": {"type": "object", "description": "The month the balance describes: {year, month}."},
            "balance": {"type": "number", "description": "What is owed, in the household's currency."}
        }
    })
}
/// The schema of `add_property`.
pub fn add_property_schema() -> Value {
    put(
        "property",
        "The property as stored: id, name, usage (MainHome or Other), owners (person id and share, summing to 1), value observations, cost basis, growth rule and pack (the pack's property facts, as `list_kinds` gives them in `property_fields`; may be left out).",
    )
}
/// The schema of `update_property`.
pub fn update_property_schema() -> Value {
    put("property", "The property as stored, replacing the one with the same id.")
}
/// The schema of `remove_property`.
pub fn remove_property_schema() -> Value {
    crate::edit::remove_schema("property")
}
/// The schema of `record_property_value`.
pub fn record_property_value_schema() -> Value {
    serde_json::json!({
        "type": "object", "additionalProperties": false, "required": ["household", "property", "as_of", "value"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "property": {"type": "string", "description": "The property's id."},
            "as_of": {"type": "object", "description": "The month the value describes: {year, month}."},
            "value": {"type": "number", "description": "The property's value, in the household's currency."}
        }
    })
}
