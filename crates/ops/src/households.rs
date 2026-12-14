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
//!   with an earlier copy, after the store keeps the current one as a snapshot; a delete moves the snapshots to the
//!   trash too. Each previews without `confirm: true`, and each works on a file that no longer reads as a household,
//!   which restoring recovers.
//!   Each writes at once and leaves nothing of the household in the session, so `undo` does not reach across it.
//!   A household with unsaved changes in the session is refused with `unsaved_changes` unless `discard_unsaved: true`
//!   is given with `confirm: true`; the preview says when that is so.
//!
//! Households are named by id, never by path (§9.4): every id goes through the store's check, so `..`, a separator or a
//! drive letter is refused as `bad_household_id`.

use std::collections::BTreeMap;

use retirecraft_core::model::assumptions::{
    AssumptionSource, AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, Tier, TierRates,
};
use retirecraft_core::model::dependant::Dependant;
use retirecraft_core::model::drawdown::DrawdownPolicy;
use retirecraft_core::model::household::{DisplayPrefs, Household, JurisRef, PersonPolicy, Scenario};
use retirecraft_core::model::ids::{PersonId, RegionId};
use retirecraft_core::model::person::Person;
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::{Issue, PackData, YearMonth};
use retirecraft_money::Currency;
use retirecraft_store::CURRENT_SCHEMA_VERSION;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::describe;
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
    #[serde(default)]
    scenario: Option<FirstPlan>,
}

/// `create_household`'s optional first plan (§11.8, #401): what the Create form asks for, and nothing else.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FirstPlan {
    name: String,
    people: BTreeMap<PersonId, PersonPolicy>,
    #[serde(default)]
    survivor_expense_factor: Option<f64>,
    #[serde(default)]
    pack: PackData,
    assumptions: FirstAssumptions,
}

/// The first plan's assumptions: the ones that may be not entered, and their sources. A value left out is not entered;
/// `sources` left out reads each value as `Entered` and each absent one as `NotEntered`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FirstAssumptions {
    #[serde(default)]
    inflation: Option<f64>,
    #[serde(default)]
    returns: TierRates,
    #[serde(default)]
    volatility: TierRates,
    #[serde(default)]
    correlation: Option<Correlation>,
    #[serde(default)]
    sources: Option<AssumptionSources>,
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
    saved_ms: Option<u64>,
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
    id_or(name, "household")
}

/// As [`id_from`], with `fallback` when `name` makes no id.
fn id_or(name: &str, fallback: &str) -> String {
    let mut id = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.get(..id.len().min(48)).unwrap_or(&id).trim_end_matches('-').to_owned();
    if retirecraft_store::check_id(&id).is_ok() { id } else { fallback.to_owned() }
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
                "The household \"{id}\" has changes in this session that are not saved. Save them first, or call again with `discard_unsaved: true` as well as `confirm: true` to lose them."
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
    // An id with no file is not a household, rather than one with no snapshots. Its metadata says so; it is not read.
    let store = session.store()?;
    if !store.file_exists(&household)? {
        let path = store.household_path(&household)?;
        return Err(retirecraft_store::StoreError::NotFound { id: household, path }.into());
    }
    let snapshots: Vec<Value> = store
        .snapshot_list(&household)?
        .into_iter()
        .map(|(snapshot, saved_ms)| json!({ "snapshot": snapshot, "saved_ms": saved_ms }))
        .collect();
    Ok(json!({ "household": household, "snapshots": snapshots }))
}

// ---- new files ----

/// An issue on the first plan, at `path`.
fn plan_issue(code: &str, path: &str, message: &str) -> Issue {
    Issue { code: code.to_owned(), path: path.to_owned(), message: message.to_owned(), citation: None }
}

/// The first plan as a scenario of a household of `people` people under the pack `pack`, with everything the form does
/// not ask for empty or at the core's default (§11.8): no streams or events, drawdown `Proportional`, no spending
/// rule, the display defaults. A couple's survivor factor left out is the pack's cited default, recorded `Cited`, or
/// not entered when the pack has none (#431). Refused with the plan's own problems: a survivor factor given for one
/// person, and a `Cited` source that is not the pack's own default.
fn first_scenario(plan: FirstPlan, pack: &str, people: usize) -> Result<Scenario, OpError> {
    let FirstPlan { name, people: policies, survivor_expense_factor, pack: decisions, assumptions } = plan;
    let mut issues = Vec::new();
    let name = name.trim().to_owned();
    if name.is_empty() {
        issues.push(plan_issue("missing_field", "scenario.name", "The plan's name can't be empty."));
    }
    // The survivor factor, and its source where the call's `sources` does not give it.
    let (survivor, survivor_source) = match (people, survivor_expense_factor) {
        (2, Some(f)) => (Some(f), None),
        (2, None) => match describe::cited_survivor(pack) {
            Some((value, source)) => (Some(value), Some(source)),
            None => (None, Some(AssumptionSource::NotEntered)),
        },
        (_, Some(_)) => {
            issues.push(plan_issue(
                "field_not_applicable",
                SURVIVOR_PATH,
                "The share of spending after the first death applies to a couple only; leave it out for one person.",
            ));
            (Some(1.0), Some(AssumptionSource::Entered))
        }
        // One person: all spending continues, a value the projection never uses (§11.8).
        (_, None) => (Some(1.0), Some(AssumptionSource::Entered)),
    };
    let FirstAssumptions { inflation, returns, volatility, correlation, sources } = assumptions;
    let mut a = Assumptions {
        inflation,
        returns,
        volatility,
        shape: ReturnShape::default(),
        deterministic_rate: DeterministicRate::default(),
        correlation,
        sweep_surplus_from: None,
        reinvest_into: None,
        survivor_expense_factor: survivor,
        sources: AssumptionSources::entered(),
    };
    a.sources = sources.unwrap_or_else(|| a.sources_from_values());
    if let Some(source) = survivor_source {
        a.sources.survivor_expense_factor = source;
    }
    // The deterministic line grows at the rate as entered (§11.8, §7.5) when a return is cited, as `describe_pack`'s
    // `deterministic_rate` says, or when a tier with a return has no volatility, since `Median` can't be worked out
    // without one and the single projection would be refused.
    let cited = Tier::ALL.iter().any(|t| matches!(a.sources.returns.get(*t), AssumptionSource::Cited { .. }));
    let spreadless = Tier::ALL.iter().any(|t| a.returns.get(*t).is_some() && a.volatility.get(*t).is_none());
    if cited || spreadless {
        a.deterministic_rate = DeterministicRate::Arithmetic;
    }
    issues.extend(describe::check_cited(pack, &a, SCENARIO_PATH)?);
    if !issues.is_empty() {
        return Err(OpError::Invalid(issues));
    }
    Ok(Scenario {
        id: id_or(&name, "plan"),
        name,
        people: policies,
        accounts: BTreeMap::new(),
        entitlements: BTreeMap::new(),
        streams: Vec::new(),
        events: Vec::new(),
        event_overrides: BTreeMap::new(),
        assumptions: a,
        drawdown: DrawdownPolicy::Proportional,
        moves: Vec::new(),
        annuities: Vec::new(),
        conversions: Vec::new(),
        spending_rule: SpendingRule::None,
        stress: Vec::new(),
        pack: decisions,
        display: DisplayPrefs::default(),
    })
}

/// Where `create_household`'s first plan is, in the paths of its errors.
const SCENARIO_PATH: &str = "scenario";
/// Where its survivor factor is.
const SURVIVOR_PATH: &str = "scenario.survivor_expense_factor";

/// A path of a problem with a household created with its first plan, as the arguments name the input (§11.8): the
/// country-free checks' `scenarios[0]…` becomes `scenario…` (its survivor factor `scenario.survivor_expense_factor`),
/// and the pack's plan paths `people[i].person.pack…` and `pack…` become `people[i].pack…` and `scenario.pack…`.
fn form_path(path: &str) -> String {
    let survivor = "scenarios[0].assumptions.survivor_expense_factor";
    if path == survivor {
        return SURVIVOR_PATH.to_owned();
    }
    if let Some(rest) = path.strip_prefix("scenarios[0]") {
        return format!("{SCENARIO_PATH}{rest}");
    }
    if path == "pack" || path.starts_with("pack.") || path.starts_with("pack[") {
        return format!("{SCENARIO_PATH}.{path}");
    }
    if path.starts_with("people[")
        && let Some((person, rest)) = path.split_once("].person.pack")
    {
        return format!("{person}].pack{rest}");
    }
    path.to_owned()
}

/// `create_household`: a household with the people and dependants given and, with `scenario`, its first plan, written
/// to the data root at once, or nothing written when either fails a check. Gives `{id, name}`.
pub fn create_household(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Create { id, name, pack, region, currency, as_of, people, dependants, scenario } = parse(args)?;
    let name = checked_name(&name)?;
    let jurisdiction = packs::find(&pack)?;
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
    let scenarios = match scenario {
        Some(plan) => vec![first_scenario(plan, &pack, people.len())?],
        None => Vec::new(),
    };
    let with_plan = !scenarios.is_empty();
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
        scenarios,
    };
    let (id, warnings) = session.create_file(household, explicit).map_err(|e| match e {
        OpError::Invalid(issues) if with_plan => {
            OpError::Invalid(issues.into_iter().map(|i| Issue { path: form_path(&i.path), ..i }).collect())
        }
        other => other,
    })?;
    Ok(created(&id, &name, warnings))
}

/// `create_sample`: one of the samples this build has, written to the data root at once as a household of its own,
/// still marked as a sample. Gives `{id, name, sample}`.
pub fn create_sample(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let CreateSample { sample: which, id } = parse(args)?;
    let found = sample(&which).ok_or_else(|| OpError::UnknownSample { sample: which.clone(), known: sample_ids() })?;
    let mut household = found.household()?;
    let explicit = id.is_some();
    // Not the sample's own id: that is reserved for the window, which may hold the sample in memory under it.
    household.id = id.unwrap_or_else(|| id_from(&household.name));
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

/// What a delete or a restore finds the household to be when it previews.
enum Current {
    /// As the session has it.
    Read(Box<Household>),
    /// A file that does not read as a household, and why. It can still be moved to the trash or restored over.
    Unreadable(OpError),
}

/// The household `id` as a preview finds it, and whether it has unsaved changes in the session. A household held in
/// memory only is `household_held`; an id with no file is `household_not_found`. With `rewrites`, for an operation that
/// writes over the file, a file from a newer version of the app is refused with `newer_schema`, as the write would be
/// (R7): such a file is never rewritten, so it is not one a preview can promise to replace.
fn current(session: &Session, id: &str, rewrites: bool) -> Result<(Current, bool), OpError> {
    let (unsaved, held) = session.standing(id);
    if held {
        return Err(OpError::Held(id.to_owned()));
    }
    if unsaved {
        return Ok((Current::Read(Box::new(session.household(id)?)), true));
    }
    session.file_hash(id)?;
    match session.household(id) {
        Ok(h) => Ok((Current::Read(Box::new(h)), false)),
        Err(e @ OpError::Store(retirecraft_store::StoreError::NewerSchema { .. })) if rewrites => Err(e),
        Err(e) => Ok((Current::Unreadable(e), false)),
    }
}

/// The preview's warnings, and its `current_unreadable` (`null` when the file reads): the unsaved changes the
/// operation would lose, and a file that does not read, which the operation takes whole (`what`).
fn preview_notes(id: &str, now: &Current, unsaved: bool, discard: bool, what: &str) -> (Vec<OpWarning>, Value) {
    let mut warnings = Vec::new();
    if unsaved {
        warnings.push(unsaved_warning(id, discard));
    }
    let unreadable = match now {
        Current::Read(_) => Value::Null,
        Current::Unreadable(e) => {
            warnings.push(
                OpWarning::new(
                    "household_unreadable",
                    format!("The file of the household \"{id}\" can't be read as a household ({e}); {what}"),
                )
                .with_data(json!({ "household": id, "code": e.code() })),
            );
            json!({ "code": e.code(), "message": e.to_string() })
        }
    };
    (warnings, unreadable)
}

/// `delete_household`: without `confirm: true`, `{preview: true, delete: {household, name}, unsaved_changes,
/// current_unreadable, next}` and nothing changes; with it, the file goes to `.trash/`, its snapshots with it, and the
/// result is `{id, deleted: true}`. A file that does not read as a household can be deleted: the preview says so, and
/// `name` is `null`.
pub fn delete_household(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Delete { household, confirm, discard_unsaved } = parse(args)?;
    if confirm {
        let warnings = session.replace_file(&household, discard_unsaved, |store, base| {
            let trashed = store.trash(&household, base)?;
            // The file is gone: snapshots left behind are a warning, not a failed delete.
            Ok(match store.trash_history(&household, &trashed) {
                Ok(_) => Vec::new(),
                Err(e) => vec![
                    OpWarning::new(
                        "history_not_trashed",
                        format!("The household was deleted, but its snapshots were not moved to the trash folder: {e}"),
                    )
                    .with_data(json!({ "household": household })),
                ],
            })
        })?;
        return Ok(with_warnings(json!({ "id": household, "deleted": true }), warnings));
    }
    let (now, unsaved) = current(session, &household, false)?;
    let what = "the whole file will be moved to the trash folder as it is.";
    let (warnings, unreadable) = preview_notes(&household, &now, unsaved, discard_unsaved, what);
    let name = match &now {
        Current::Read(h) => json!(h.name),
        Current::Unreadable(_) => Value::Null,
    };
    Ok(with_warnings(
        json!({
            "preview": true,
            "delete": { "household": household, "name": name },
            "unsaved_changes": unsaved,
            "current_unreadable": unreadable,
            "next": "Nothing was changed. Ask the user, then call again with `confirm: true`; the household's file and its snapshots are moved to the trash folder, and `undo` does not bring them back.",
        }),
        warnings,
    ))
}

/// The time of the one snapshot of `household` numbered `snapshot` (and taken at `saved_ms`, when given), to load it
/// by. Two snapshots can share a number when the data folder is synced from two machines: then `saved_ms` must say
/// which, and without it the call is refused with `bad_arguments` listing their times.
fn pick(
    store: &retirecraft_store::Store,
    household: &str,
    snapshot: u64,
    saved_ms: Option<u64>,
) -> Result<Option<u64>, OpError> {
    let matching: Vec<Option<u64>> = store
        .snapshot_list(household)?
        .into_iter()
        .filter(|(s, ms)| *s == snapshot && (saved_ms.is_none() || *ms == saved_ms))
        .map(|(_, ms)| ms)
        .collect();
    match matching.as_slice() {
        [] => Err(OpError::NoSnapshot { household: household.to_owned(), snapshot }),
        [one] => Ok(*one),
        several => {
            let times: Vec<String> =
                several.iter().map(|ms| ms.map_or_else(|| "unknown".to_owned(), |ms| ms.to_string())).collect();
            Err(OpError::BadArgs(format!(
                "the household {household:?} has {} snapshots numbered {snapshot}; give `saved_ms` to say which: {}",
                several.len(),
                times.join(", ")
            )))
        }
    }
}

/// `restore_snapshot`: without `confirm: true`, `{preview: true, restore: {household, snapshot, saved_ms}, changed,
/// unsaved_changes, current_unreadable, next}`, where `changed` lists the paths at which the snapshot differs from the
/// household as the session has it (`null` when the file does not read); with it, the file becomes the snapshot (the
/// file it replaces is kept as the newest snapshot, as it is) and the result is `{id, snapshot, saved_ms, written}`.
/// Restoring is how a file that no longer reads is recovered.
pub fn restore_snapshot(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Restore { household, snapshot, saved_ms, confirm, discard_unsaved } = parse(args)?;
    let missing = || OpError::NoSnapshot { household: household.clone(), snapshot };
    if confirm {
        let (time, written) = session.replace_file(&household, discard_unsaved, |store, base| {
            let time = pick(store, &household, snapshot, saved_ms)?;
            let earlier = store.load_snapshot(&household, snapshot, time)?.ok_or_else(missing)?;
            let saved = store.save_checked(&earlier.household, Some(base), &|h| {
                retirecraft_core::validation::validate_household(h)
            })?;
            Ok((time, saved.written))
        })?;
        return Ok(json!({ "id": household, "snapshot": snapshot, "saved_ms": time, "written": written }));
    }
    let (now, unsaved) = current(session, &household, true)?;
    let store = session.store()?;
    let time = pick(store, &household, snapshot, saved_ms)?;
    let earlier = store.load_snapshot(&household, snapshot, time)?.ok_or_else(missing)?;
    let changed = match &now {
        Current::Read(h) => {
            let as_json =
                |h: &Household| serde_json::to_value(h).map_err(|e| OpError::Internal(format!("as JSON: {e}")));
            let mut changed = Vec::new();
            crate::what_if::diff("", &as_json(h)?, &as_json(&earlier.household)?, &mut changed);
            json!(changed)
        }
        Current::Unreadable(_) => Value::Null,
    };
    let what = "the whole file will be replaced by the snapshot, and kept as the newest snapshot as it is.";
    let (warnings, unreadable) = preview_notes(&household, &now, unsaved, discard_unsaved, what);
    Ok(with_warnings(
        json!({
            "preview": true,
            "restore": { "household": household, "snapshot": snapshot, "saved_ms": time },
            "changed": changed,
            "unsaved_changes": unsaved,
            "current_unreadable": unreadable,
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
            "id": {"type": "string", "description": "The new household's id: lower-case letters, digits and `-`. Made from the name when left out, and then made free if it is taken; refused with `household_exists` when given and taken, and when it is a sample's id."},
            "name": {"type": "string"},
            "pack": {"type": "string", "description": "The pack it plans under (see `about`)."},
            "region": {"type": ["string", "null"], "description": "One of the pack's regions; required when the pack has regions, and left out when it has none."},
            "currency": {"type": "string", "description": "An ISO 4217 code."},
            "as_of": {"type": "object", "description": "The month the household's balances describe: `{year, month}`."},
            "people": {"type": "array", "description": "One or two people, each as stored: `{id, name, birth, pack}`.", "items": {"type": "object"}},
            "dependants": {"type": "array", "description": "Dependants, each as stored.", "items": {"type": "object"}},
            "scenario": first_plan_schema()
        }),
        &["name", "pack", "currency", "as_of", "people"],
    )
}

/// The schema of `create_household`'s optional first plan.
fn first_plan_schema() -> Value {
    let rate = json!({"type": ["number", "null"]});
    let tiers = json!({
        "type": "object", "additionalProperties": false,
        "properties": Tier::ALL.iter().map(|t| (t.name().to_owned(), rate.clone())).collect::<serde_json::Map<_, _>>(),
    });
    json!({
        "type": "object", "additionalProperties": false,
        "description": "The household's first plan, written with it or not at all. Everything else in it starts empty or at the core's default: no streams or events, drawdown `Proportional`, no spending rule, the display defaults. Left out, the household has no scenario.",
        "required": ["name", "people", "assumptions"],
        "properties": {
            "name": {"type": "string", "description": "The plan's name; its id is made from it."},
            "people": {"type": "object", "description": "For each person, by id: `{retirement: {year, month}, life_expectancy_age}`.", "additionalProperties": {"type": "object"}},
            "survivor_expense_factor": {"type": "number", "description": "For a couple, optional: the share of spending that continues after the first death, 0 to 1, recorded `Entered` unless `assumptions.sources.survivor_expense_factor` says otherwise. Left out for a couple, it is the pack's cited default (`describe_pack`'s `defaults.survivor_expense_factor`), recorded `Cited`, or not entered when the pack has none, so a run is refused with `assumption_not_entered` until it is set with `set_assumptions`. Left out for one person, for whom 1 is stored."},
            "pack": {"type": "object", "description": "The pack's scenario fields (`describe_pack`'s `scenario_fields`); `{}` when left out. A field of type `Person` takes the id of one of the household's people."},
            "assumptions": {
                "type": "object", "additionalProperties": false,
                "description": "Inflation, each tier's return and volatility, and the correlation; each left out or null is not entered. `sources` gives each one's source as stored (`Entered`, `NotEntered` or `{Cited: {pack, source, figures_year}}`), and may be left out, when each value reads as `Entered`. A `Cited` source must be the household's pack's own default as `describe_pack` gives it, or the call is refused with `assumption_source_mismatch`. The deterministic rate is `Arithmetic` when a return is cited or a tier with a return has no volatility, else `Median`.",
                "properties": {
                    "inflation": rate,
                    "returns": tiers,
                    "volatility": tiers,
                    "correlation": {"description": "`{Uniform: <value>}` or `{Matrix: [[...]]}`, or null."},
                    "sources": {"type": "object"}
                }
            }
        }
    })
}

/// The schema of `create_sample`.
pub fn create_sample_schema() -> Value {
    let ids: Vec<&str> = SAMPLES.iter().map(|s| s.id).collect();
    let mut which = json!({"type": "string", "description": "Which sample (see `list_households`)."});
    // A build with no sample has no value to list, and an empty `enum` is not a schema every client takes.
    if !ids.is_empty()
        && let Some(map) = which.as_object_mut()
    {
        map.insert("enum".to_owned(), json!(ids));
    }
    object(
        json!({
            "sample": which,
            "id": {"type": "string", "description": "The id it gets in the data folder. Made from the sample's name when left out, and then made free if it is taken; refused with `household_exists` when given and taken. A sample's own id is reserved and never given to a file."}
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
            "id": {"type": "string", "description": "The copy's id. Made from the name when left out, and then made free if it is taken; refused with `household_exists` when given and taken, and when it is a sample's id."}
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
            "saved_ms": {"type": "integer", "minimum": 0, "description": "The snapshot's `saved_ms`, from `list_snapshots`: needed only when two snapshots share the number, as in a folder synced from two machines."},
            "confirm": {"type": "boolean", "description": "Restore. Without it, nothing changes and the result lists what would change."},
            "discard_unsaved": discard_arg()
        }),
        &["household", "snapshot"],
    )
}
