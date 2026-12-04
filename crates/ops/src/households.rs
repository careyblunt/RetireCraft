//! The Households group of the catalogue (docs/07 §9.2, #148): the household files in the data root, for the Start
//! screen (§11.2) and for agents.
//!
//! - **Reads.** `list_households` gives every household in the data root and the samples this build has;
//!   `get_household` gives one whole; `list_snapshots` gives the copies kept in `.history/` (§8.1), oldest first.
//! - **New files.** `create_household`, `create_sample` and `duplicate_household` write a new file at once, after every
//!   check an edit makes (the country-free ones, and the pack's checks of each scenario's plan, R2). They are not in the
//!   session's journal: there is no household before them for `undo` to go back to.
//! - **Rename.** `rename_household` changes the household's name, never its id, through [`Session::edit`] as any edit
//!   does: it is journalled, an open household's session copy changes, and it is written by `save`.
//! - **Destructive** (§9.4). `delete_household` moves the file to `.trash/`, and `restore_snapshot` replaces the file
//!   with an earlier copy, after the store keeps the current one as a snapshot. Each previews without `confirm: true`.
//!   Each writes at once and leaves nothing of the household in the session, so `undo` does not reach across it.
//!   A household with unsaved changes in the session is refused with `unsaved_changes` unless `discard_unsaved: true`
//!   is given with `confirm: true`; the preview says when that is so.
//!
//! Households are named by id, never by path (§9.4): every id goes through the store's check, so `..`, a separator or a
//! drive letter is refused as `bad_household_id`.

use retirecraft_core::YearMonth;
use retirecraft_core::model::dependant::Dependant;
use retirecraft_core::model::household::{Household, JurisRef};
use retirecraft_core::model::ids::RegionId;
use retirecraft_core::model::person::Person;
use retirecraft_money::Currency;
use retirecraft_store::CURRENT_SCHEMA_VERSION;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::packs;
use crate::project::RunControl;
use crate::sample::{SAMPLES, sample};
use crate::session::Session;
use crate::warning::{OpWarning, with_warnings};

/// `list_households`.
pub const LIST_HOUSEHOLDS: &str = "list_households";
/// `get_household`.
pub const GET_HOUSEHOLD: &str = "get_household";
/// `create_household`.
pub const CREATE_HOUSEHOLD: &str = "create_household";
/// `create_sample`.
pub const CREATE_SAMPLE: &str = "create_sample";
/// `rename_household`.
pub const RENAME_HOUSEHOLD: &str = "rename_household";
/// `duplicate_household`.
pub const DUPLICATE_HOUSEHOLD: &str = "duplicate_household";
/// `delete_household`.
pub const DELETE_HOUSEHOLD: &str = "delete_household";
/// `list_snapshots`.
pub const LIST_SNAPSHOTS: &str = "list_snapshots";
/// `restore_snapshot`.
pub const RESTORE_SNAPSHOT: &str = "restore_snapshot";

/// The longest name a household may have, in characters.
const MAX_NAME: usize = 200;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfHousehold {
    household: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    #[serde(default)]
    id: Option<String>,
    name: String,
    pack: String,
    #[serde(default)]
    region: Option<RegionId>,
    currency: String,
    as_of: YearMonth,
    people: Vec<Person>,
    #[serde(default)]
    dependants: Vec<Dependant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateSample {
    sample: String,
    #[serde(default)]
    id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rename {
    household: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Duplicate {
    household: String,
    name: String,
    #[serde(default)]
    id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Delete {
    household: String,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    discard_unsaved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Restore {
    household: String,
    snapshot: u64,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    discard_unsaved: bool,
}

/// Refuses any argument: `null` and `{}` are the only ones.
fn no_args(args: &Value) -> Result<(), OpError> {
    match args {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(OpError::BadArgs("this operation takes no arguments".to_owned())),
    }
}

/// A name with its ends trimmed: refused when that leaves nothing, or is longer than [`MAX_NAME`].
fn checked_name(name: &str) -> Result<String, OpError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(OpError::BadArgs("a household's name can't be empty".to_owned()));
    }
    if name.chars().count() > MAX_NAME {
        return Err(OpError::BadArgs(format!("a household's name has at most {MAX_NAME} characters")));
    }
    Ok(name.to_owned())
}

/// An id made from `name`: its letters and digits in lower case, with one `-` for each run of anything else, cut to 48
/// characters; `household` when that leaves nothing that is an id. The store's check of ids decides what is one.
fn id_from(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.get(..id.len().min(48)).unwrap_or(&id).trim_end_matches('-').to_owned();
    if retirecraft_store::check_id(&id).is_ok() { id } else { "household".to_owned() }
}

/// The id a new household gets: `id` when given, which must be free; else one made from `name`, made free.
fn new_id(id: Option<String>, name: &str) -> (String, bool) {
    match id {
        Some(id) => (id, true),
        None => (id_from(name), false),
    }
}

/// The ids of the samples this build has, comma-separated; `none` when it has none.
fn sample_ids() -> String {
    let ids: Vec<&str> = SAMPLES.iter().map(|s| s.id).collect();
    if ids.is_empty() { "none".to_owned() } else { ids.join(", ") }
}

/// What a write of a new household gives back.
fn created(id: &str, name: &str, warnings: Vec<OpWarning>) -> Value {
    with_warnings(json!({ "id": id, "name": name }), warnings)
}

/// The warning a preview carries when the household has unsaved changes in the session.
fn unsaved_warning(id: &str, discard: bool) -> OpWarning {
    if discard {
        OpWarning::new(
            "unsaved_changes_discarded",
            format!("The household \"{id}\" has changes in this session that are not saved; they will be lost."),
        )
    } else {
        OpWarning::new(
            "unsaved_changes",
            format!(
                "The household \"{id}\" has changes in this session that are not saved. Save them first, or call \
                 again with `discard_unsaved: true` as well as `confirm: true` to lose them."
            ),
        )
    }
}

// ---- reads ----

/// `list_households`: `{households: [{id, name, sample, pack, region, currency, unsaved}], samples: [{id, pack,
/// name}]}`, the households in id order and each as the session has it (its unsaved changes included). A file that
/// does not read is left out of `households` and named in a `household_unreadable` warning with its error's code.
pub fn list_households(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    no_args(&args)?;
    let ids = session.store()?.list()?;
    let mut households = Vec::new();
    let mut warnings = Vec::new();
    for id in ids {
        match session.household(&id) {
            Ok(h) => households.push(json!({
                "id": h.id,
                "name": h.name,
                "sample": h.sample,
                "pack": h.jurisdiction.pack,
                "region": h.jurisdiction.region,
                "currency": h.currency,
                "unsaved": session.standing(&id).0,
            })),
            Err(e) => warnings.push(
                OpWarning::new("household_unreadable", format!("The household \"{id}\" could not be read: {e}"))
                    .with_data(json!({ "household": id, "code": e.code() })),
            ),
        }
    }
    let mut samples = Vec::new();
    for s in SAMPLES {
        let h = s.household()?;
        samples.push(json!({ "id": s.id, "pack": s.pack, "name": h.name }));
    }
    Ok(with_warnings(json!({ "households": households, "samples": samples }), warnings))
}

/// `get_household`: `{household, unsaved}`, the whole household as the session has it.
pub fn get_household(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfHousehold { household } = parse(args)?;
    let h = session.household(&household)?;
    let h = serde_json::to_value(&h).map_err(|e| OpError::Internal(format!("the household as JSON: {e}")))?;
    Ok(json!({ "household": h, "unsaved": session.standing(&household).0 }))
}

/// `list_snapshots`: `{household, snapshots: [{snapshot, saved_ms}]}`, oldest first. `snapshot` is the number
/// `restore_snapshot` takes; `saved_ms` is when it was kept, in milliseconds since 1970-01-01 UTC (`null` if unknown).
pub fn list_snapshots(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfHousehold { household } = parse(args)?;
    let snapshots: Vec<Value> = session
        .store()?
        .snapshot_list(&household)?
        .into_iter()
        .map(|(snapshot, saved_ms)| json!({ "snapshot": snapshot, "saved_ms": saved_ms }))
        .collect();
    Ok(json!({ "household": household, "snapshots": snapshots }))
}

// ---- new files ----

/// `create_household`: a household with the people and dependants given and nothing else, no scenario among it,
/// written to the data root at once. Gives `{id, name}`.
pub fn create_household(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Create { id, name, pack, region, currency, as_of, people, dependants } = parse(args)?;
    let name = checked_name(&name)?;
    let jurisdiction = packs::pack(&pack).ok_or_else(|| OpError::UnknownPack(pack.clone()))?;
    let regions: Vec<&str> = jurisdiction.regions().iter().map(|r| r.id.as_str()).collect();
    let known = if regions.is_empty() { "none".to_owned() } else { regions.join(", ") };
    match &region {
        Some(r) if !regions.contains(&r.as_str()) => {
            return Err(OpError::UnknownRegion { pack, region: r.clone(), known });
        }
        None if !regions.is_empty() => return Err(OpError::UnknownRegion { pack, region: String::new(), known }),
        _ => {}
    }
    Currency::from_code(&currency).map_err(|_| OpError::UnknownCurrency(currency.clone()))?;
    let (id, explicit) = new_id(id, &name);
    let household = Household {
        schema_version: CURRENT_SCHEMA_VERSION,
        id,
        name: name.clone(),
        sample: false,
        jurisdiction: JurisRef { pack, region },
        currency,
        as_of,
        people,
        dependants,
        accounts: Vec::new(),
        liabilities: Vec::new(),
        properties: Vec::new(),
        events: Vec::new(),
        entitlements: Vec::new(),
        sources: Vec::new(),
        scenarios: Vec::new(),
    };
    let (id, warnings) = session.create_file(household, explicit)?;
    Ok(created(&id, &name, warnings))
}

/// `create_sample`: one of the samples this build has, written to the data root at once as a household of its own,
/// still marked as a sample. Gives `{id, name, sample}`.
pub fn create_sample(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let CreateSample { sample: which, id } = parse(args)?;
    let found = sample(&which).ok_or_else(|| OpError::UnknownSample { sample: which.clone(), known: sample_ids() })?;
    let mut household = found.household()?;
    let explicit = id.is_some();
    household.id = id.unwrap_or_else(|| found.id.to_owned());
    household.sample = true;
    let name = household.name.clone();
    let (id, warnings) = session.create_file(household, explicit)?;
    let mut result = created(&id, &name, warnings);
    if let Some(map) = result.as_object_mut() {
        map.insert("sample".to_owned(), json!(found.id));
    }
    Ok(result)
}

/// `duplicate_household`: a copy of the household as the session has it (its unsaved changes included) under a new
/// id and the name given, written to the data root at once. Gives `{id, name, from}`.
pub fn duplicate_household(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Duplicate { household: from, name, id } = parse(args)?;
    let name = checked_name(&name)?;
    let mut copy = session.household(&from)?;
    let (id, explicit) = new_id(id, &name);
    copy.id = id;
    copy.name = name.clone();
    let (id, warnings) = session.create_file(copy, explicit)?;
    let mut result = created(&id, &name, warnings);
    if let Some(map) = result.as_object_mut() {
        map.insert("from".to_owned(), json!(from));
    }
    Ok(result)
}

// ---- rename ----

/// `rename_household`: a new name, the same id. An edit like any other: journalled, and written by `save`.
pub fn rename_household(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Rename { household, name } = parse(args)?;
    let name = checked_name(&name)?;
    let to = name.clone();
    let edited = session.edit(RENAME_HOUSEHOLD, &household, move |h| {
        h.name = to;
        Ok(())
    })?;
    Ok(with_warnings(json!({ "id": household, "name": name }), edited.warnings))
}

// ---- destructive ----

/// `delete_household`: without `confirm: true`, `{preview: true, delete: {household, name}, unsaved_changes, next}`
/// and nothing changes; with it, the file goes to `.trash/` and the result is `{id, deleted: true}`.
pub fn delete_household(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Delete { household, confirm, discard_unsaved } = parse(args)?;
    if confirm {
        session.replace_file(&household, discard_unsaved, |store, base| Ok(store.trash(&household, base)?))?;
        return Ok(json!({ "id": household, "deleted": true }));
    }
    let h = session.household(&household)?;
    let (unsaved, held) = session.standing(&household);
    if held {
        return Err(OpError::Held(household));
    }
    let warnings = if unsaved { vec![unsaved_warning(&household, discard_unsaved)] } else { Vec::new() };
    Ok(with_warnings(
        json!({
            "preview": true,
            "delete": { "household": household, "name": h.name },
            "unsaved_changes": unsaved,
            "next": "Nothing was changed. Ask the user, then call again with `confirm: true`; the household's file is moved to the trash folder, and `undo` does not bring it back.",
        }),
        warnings,
    ))
}

/// `restore_snapshot`: without `confirm: true`, `{preview: true, restore: {household, snapshot}, changed,
/// unsaved_changes, next}`, where `changed` lists the paths at which the snapshot differs from the household as the
/// session has it; with it, the file becomes the snapshot (the file it replaces is kept as the newest snapshot) and the
/// result is `{id, snapshot, written}`.
pub fn restore_snapshot(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Restore { household, snapshot, confirm, discard_unsaved } = parse(args)?;
    let missing = || OpError::NoSnapshot { household: household.clone(), snapshot };
    if confirm {
        let written = session.replace_file(&household, discard_unsaved, |store, base| {
            let earlier = store.load_snapshot(&household, snapshot)?.ok_or_else(missing)?;
            let saved = store.save_checked(&earlier.household, Some(base), &|h| {
                retirecraft_core::validation::validate_household(h)
            })?;
            Ok(saved.written)
        })?;
        return Ok(json!({ "id": household, "snapshot": snapshot, "written": written }));
    }
    let current = session.household(&household)?;
    let (unsaved, held) = session.standing(&household);
    if held {
        return Err(OpError::Held(household));
    }
    let earlier = session.store()?.load_snapshot(&household, snapshot)?.ok_or_else(missing)?;
    let as_json = |h: &Household| serde_json::to_value(h).map_err(|e| OpError::Internal(format!("as JSON: {e}")));
    let mut changed = Vec::new();
    crate::what_if::diff("", &as_json(&current)?, &as_json(&earlier.household)?, &mut changed);
    let warnings = if unsaved { vec![unsaved_warning(&household, discard_unsaved)] } else { Vec::new() };
    Ok(with_warnings(
        json!({
            "preview": true,
            "restore": { "household": household, "snapshot": snapshot },
            "changed": changed,
            "unsaved_changes": unsaved,
            "next": "Nothing was changed. Ask the user, then call again with `confirm: true`; the file the snapshot replaces is kept as the newest snapshot, and `undo` does not reach across the restore.",
        }),
        warnings,
    ))
}

// ---- schemas ----

fn household_arg() -> Value {
    json!({"type": "string", "description": "The household's id (never a path)."})
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": properties, "required": required})
}

/// The schema of `list_households`.
pub fn list_households_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {}})
}

/// The schema of `get_household` and `list_snapshots`.
pub fn of_household_schema() -> Value {
    object(json!({ "household": household_arg() }), &["household"])
}

/// The schema of `create_household`.
pub fn create_household_schema() -> Value {
    object(
        json!({
            "id": {"type": "string", "description": "The new household's id: lower-case letters, digits and `-`. Made from the name when left out, and then made free if it is taken; refused with `household_exists` when given and taken."},
            "name": {"type": "string"},
            "pack": {"type": "string", "description": "The pack it plans under (see `about`)."},
            "region": {"type": ["string", "null"], "description": "One of the pack's regions; required when the pack has regions, and left out when it has none."},
            "currency": {"type": "string", "description": "An ISO 4217 code."},
            "as_of": {"type": "object", "description": "The month the household's balances describe: `{year, month}`."},
            "people": {"type": "array", "description": "One or two people, each as stored: `{id, name, birth, pack}`.", "items": {"type": "object"}},
            "dependants": {"type": "array", "description": "Dependants, each as stored.", "items": {"type": "object"}}
        }),
        &["name", "pack", "currency", "as_of", "people"],
    )
}

/// The schema of `create_sample`.
pub fn create_sample_schema() -> Value {
    let ids: Vec<&str> = SAMPLES.iter().map(|s| s.id).collect();
    object(
        json!({
            "sample": {"type": "string", "enum": ids, "description": "Which sample (see `list_households`)."},
            "id": {"type": "string", "description": "The id it gets in the data folder. The sample's own id when left out, made free if it is taken; refused with `household_exists` when given and taken."}
        }),
        &["sample"],
    )
}

/// The schema of `rename_household`.
pub fn rename_household_schema() -> Value {
    object(json!({ "household": household_arg(), "name": {"type": "string"} }), &["household", "name"])
}

/// The schema of `duplicate_household`.
pub fn duplicate_household_schema() -> Value {
    object(
        json!({
            "household": household_arg(),
            "name": {"type": "string", "description": "The copy's name."},
            "id": {"type": "string", "description": "The copy's id. Made from the name when left out, and then made free if it is taken; refused with `household_exists` when given and taken."}
        }),
        &["household", "name"],
    )
}

fn discard_arg() -> Value {
    json!({"type": "boolean", "description": "With `confirm: true`, go ahead even though the household has changes in this session that are not saved, which are lost. Refused with `unsaved_changes` without it."})
}

/// The schema of `delete_household`.
pub fn delete_household_schema() -> Value {
    object(
        json!({
            "household": household_arg(),
            "confirm": {"type": "boolean", "description": "Delete. Without it, nothing changes and the result says what would happen."},
            "discard_unsaved": discard_arg()
        }),
        &["household"],
    )
}

/// The schema of `restore_snapshot`.
pub fn restore_snapshot_schema() -> Value {
    object(
        json!({
            "household": household_arg(),
            "snapshot": {"type": "integer", "minimum": 0, "description": "The snapshot's number, from `list_snapshots`."},
            "confirm": {"type": "boolean", "description": "Restore. Without it, nothing changes and the result lists what would change."},
            "discard_unsaved": discard_arg()
        }),
        &["household", "snapshot"],
    )
}
