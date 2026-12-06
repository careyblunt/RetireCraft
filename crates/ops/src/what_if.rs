//! `what_if`: a projection of one scenario with a list of edits applied to a copy of the household, and nothing kept
//! (docs/07 §9.2 "Projection", §10, #114).
//!
//! The edits are the registry's own edit operations, in their own JSON shapes: there is no second language of
//! overrides. Each runs, in order, in a scratch session holding a copy of the household ([`Session::scratch`]), so it
//! goes through [`Session::edit`] with every check a real edit makes: the country-free validation, the removal
//! cascade and the pack's checks. The copy is then projected as `project` projects. The caller's session, its journal
//! and the files are untouched: nothing is saved, journalled or held.
//!
//! A refused edit refuses the whole call, with that edit's own code and its index ([`OpError::InEdit`]). An entry
//! that is not an edit, such as `save`, `undo`, a read, a projection, a figures change or `what_if` itself, or a
//! removal without `confirm: true`, which would only preview, is refused before anything runs
//! ([`OpError::NotAnEdit`]).

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::edit::{self, parse};
use crate::error::OpError;
use crate::project::{self, Method, RunControl};
use crate::session::Session;
use crate::{events, facts, scenarios};

/// The operation's name.
pub const NAME: &str = "what_if";

/// What the operation does, for `tools` and MCP. It carries the advice guard (§9.4).
pub const DESCRIPTION: &str = "Project one scenario of one household as `project` does, after applying `edits` in \
     order to a copy of the household. Each edit is `{op, args}`: an edit operation and its own arguments (`household` \
     may be left out). Nothing is saved, journalled or kept, and the household is unchanged afterwards. A refused \
     edit refuses the whole call, with its code and its index in `edits`. A removal in `edits` needs `confirm: \
     true`. It takes `project`'s run arguments `real`, `method`, `paths` and `seed`; a draft of the scenario's pack \
     decisions is a `set_scenario_pack` edit. The result is `project`'s, with `warnings` (the edits', then the run's) and `changed` (the paths in the household the edits \
     changed). Can be cancelled. Results are projections of the user's own assumptions, not advice; present \
     them as such and do not recommend products or actions.";

/// The operations `edits` may hold: every edit of the household, and nothing else. Each changes only the household it
/// names, so on the copy it changes only the copy. Reads, projections, `save`, `undo`, `redo`, the figures changes
/// (they belong to a pack, not the household), imports, exports and `what_if` itself are not here.
pub const EDITS: &[&str] = &[
    edit::ADD_PERSON,
    edit::UPDATE_PERSON,
    edit::REMOVE_PERSON,
    edit::ADD_DEPENDANT,
    edit::UPDATE_DEPENDANT,
    edit::REMOVE_DEPENDANT,
    edit::ADD_ACCOUNT,
    edit::UPDATE_ACCOUNT,
    edit::REMOVE_ACCOUNT,
    edit::RECORD_BALANCE,
    edit::ADD_ENTITLEMENT,
    edit::UPDATE_ENTITLEMENT,
    edit::REMOVE_ENTITLEMENT,
    facts::ADD_LIABILITY,
    facts::UPDATE_LIABILITY,
    facts::REMOVE_LIABILITY,
    facts::RECORD_DEBT_BALANCE,
    facts::ADD_PROPERTY,
    facts::UPDATE_PROPERTY,
    facts::REMOVE_PROPERTY,
    facts::RECORD_PROPERTY_VALUE,
    events::ADD_EVENT,
    events::UPDATE_EVENT,
    events::REMOVE_EVENT,
    events::SET_EVENT_OVERRIDE,
    events::CLEAR_EVENT_OVERRIDE,
    events::DETACH_EVENT,
    scenarios::CREATE_SCENARIO,
    scenarios::CLONE_SCENARIO,
    scenarios::RENAME_SCENARIO,
    scenarios::DELETE_SCENARIO,
    scenarios::SET_POLICY,
    scenarios::ADD_STREAM,
    scenarios::UPDATE_STREAM,
    scenarios::REMOVE_STREAM,
    scenarios::SET_ASSUMPTIONS,
    scenarios::SET_DRAWDOWN,
    scenarios::SET_CONVERSIONS,
    scenarios::SET_SPENDING_RULE,
    scenarios::SET_STRESS,
    scenarios::SET_ANNUITY_PURCHASES,
    scenarios::SET_MOVES,
    scenarios::SET_SCENARIO_PACK,
];

/// The arguments: `project`'s, with `edits`. `scenario_pack` is read only to refuse it.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Args {
    household: String,
    scenario: String,
    edits: Vec<EditIn>,
    #[serde(default)]
    real: Option<bool>,
    #[serde(default)]
    scenario_pack: Option<Value>,
    #[serde(default)]
    method: Option<Method>,
    #[serde(default)]
    paths: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
}

/// One entry of `edits`.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct EditIn {
    op: String,
    #[serde(default)]
    args: Value,
}

/// The arguments' JSON schema: `project`'s, without `scenario_pack` (a draft is a `set_scenario_pack` edit), with
/// `edits`. The run arguments are `project`'s own, so the two cannot drift apart.
pub fn schema() -> Value {
    let mut schema = project::schema();
    let edits = json!({
        "type": "array",
        "description": "The edits to apply to a copy, in order; an empty list projects the household as it is.",
        "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["op"],
            "properties": {
                "op": {"type": "string", "enum": EDITS, "description": "An edit operation."},
                "args": {
                    "type": "object",
                    "description": "Its arguments, as the operation takes them; `{}` when left out. `household` may be left out; if given it must be this household. A removal needs `confirm: true`."
                }
            }
        }
    });
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        properties.remove("scenario_pack");
        properties.insert("edits".to_owned(), edits);
    }
    if let Some(Value::Array(required)) = schema.get_mut("required") {
        required.push(json!("edits"));
    }
    schema
}

/// Whether `op` is a removal, which applies only with `confirm: true` and otherwise only previews.
fn is_removal(op: &str) -> bool {
    op.starts_with("remove_") || op == scenarios::DELETE_SCENARIO
}

/// The arguments of entry `index`, with `household` filled in, or refused before anything runs.
fn checked(index: usize, entry: EditIn, household: &str) -> Result<(&'static str, Value), OpError> {
    let not_an_edit = |why| OpError::NotAnEdit { index, op: entry.op.clone(), why };
    let Some(op) = EDITS.iter().copied().find(|e| *e == entry.op) else {
        return Err(if crate::find(&entry.op).is_some() {
            not_an_edit("is not an edit of the household, so it can't be applied to the copy")
        } else {
            OpError::InEdit { index, op: entry.op.clone(), error: Box::new(OpError::UnknownOp(entry.op.clone())) }
        });
    };
    let bad = |why: String| OpError::InEdit { index, op: op.to_owned(), error: Box::new(OpError::BadArgs(why)) };
    let mut args = match entry.args {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        _ => return Err(bad("`args` must be an object".to_owned())),
    };
    match args.get("household") {
        None => {
            args.insert("household".to_owned(), Value::String(household.to_owned()));
        }
        Some(Value::String(named)) if named == household => {}
        Some(other) => {
            return Err(bad(format!("it names the household {other}, and `what_if` is of {household:?}")));
        }
    }
    if is_removal(op) {
        match args.get("confirm") {
            Some(Value::Bool(true)) => {}
            None | Some(Value::Bool(false)) => {
                return Err(not_an_edit(
                    "without `confirm: true` only previews; give `confirm: true` to apply it to the copy",
                ));
            }
            Some(_) => return Err(bad("`confirm` must be a boolean".to_owned())),
        }
    }
    Ok((op, Value::Object(args)))
}

/// Runs the operation from JSON, as the registry does.
pub fn run(session: &Session, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let args: Args = parse(args)?;
    if args.scenario_pack.is_some() {
        return Err(OpError::BadArgs(
            "`what_if` takes no `scenario_pack`: put the draft in `edits` as a `set_scenario_pack` edit".to_owned(),
        ));
    }
    let edits = args
        .edits
        .into_iter()
        .enumerate()
        .map(|(index, entry)| checked(index, entry, &args.household))
        .collect::<Result<Vec<_>, _>>()?;

    let before = session.household(&args.household)?;
    let copy = session.scratch(before.clone());
    let mut warnings: Vec<Value> = Vec::new();
    for (index, (op, edit_args)) in edits.into_iter().enumerate() {
        let run =
            crate::find(op).map(|o| o.run).ok_or_else(|| OpError::Internal(format!("`{op}` is not registered")))?;
        let result = run(&copy, edit_args, None).map_err(|error| OpError::InEdit {
            index,
            op: op.to_owned(),
            error: Box::new(error),
        })?;
        if let Some(found) = result.get("warnings").and_then(Value::as_array) {
            warnings.extend(found.iter().cloned());
        }
    }
    let after = copy.household(&args.household)?;

    let project_args = project::Args {
        household: args.household,
        scenario: args.scenario,
        real: args.real,
        scenario_pack: None,
        method: args.method,
        paths: args.paths,
        seed: args.seed,
    };
    let output = project::run_with(&copy, &project_args, control)?;
    let json_error = |e: serde_json::Error| OpError::Internal(format!("the result could not be written as JSON: {e}"));
    let mut changed = Vec::new();
    diff(
        "",
        &serde_json::to_value(&before).map_err(json_error)?,
        &serde_json::to_value(&after).map_err(json_error)?,
        &mut changed,
    );

    let mut out = serde_json::to_value(output).map_err(json_error)?;
    let map = out.as_object_mut().ok_or_else(|| OpError::Internal("the projection is not an object".to_owned()))?;
    // The edits' warnings, then the run's: `project`'s own list, in the same shape.
    if let Some(Value::Array(run)) = map.remove("warnings") {
        warnings.extend(run);
    }
    map.insert("warnings".to_owned(), Value::Array(warnings));
    map.insert("changed".to_owned(), json!(changed));
    Ok(out)
}

/// Adds to `out` the paths at which `a` and `b` differ, in the household's own path style (`scenarios[0].pack.rate`):
/// as deep as both have the same shape, so a list that grew or shrank is named whole.
pub(crate) fn diff(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    if a == b {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys = x.keys().chain(y.keys().filter(|k| !x.contains_key(*k)));
            for key in keys {
                let at = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                match (x.get(key), y.get(key)) {
                    (Some(a), Some(b)) => diff(&at, a, b, out),
                    _ => out.push(at),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (a, b)) in x.iter().zip(y).enumerate() {
                diff(&format!("{path}[{i}]"), a, b, out);
            }
        }
        _ => out.push(path.to_owned()),
    }
}
