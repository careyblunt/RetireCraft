//! The figures group (docs/07 §9.2, §6.4, §8.2): what a pack's built-in figures are for each tax year, what the user
//! has changed, and what a run uses; and the change itself.
//!
//! The built-in figures are the pack's and change only through the yearly figures procedure, a revision at a time (R4).
//! What the user changes is a file of overrides in the data root (`figures/<pack>-<year>.yaml`), kept apart from every
//! household because it belongs to the pack. `set_figures` changes it through the session's journal, so it can be
//! undone and is written by `save`, and the pack refuses what is not a figure it has, is out of range or is derived
//! from others.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use retirecraft_core::{FigureInfo, Issue, Jurisdiction};
use retirecraft_store::format::decode_figures;
use retirecraft_store::{FiguresFile, StoreError};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::packs::{self, pack};
use crate::project::RunControl;
use crate::session::Session;
use crate::warning::{OpWarning, with_warnings};

/// `get_figures`.
pub const GET_FIGURES: &str = "get_figures";
/// `set_figures`.
pub const SET_FIGURES: &str = "set_figures";
/// `reset_figures`.
pub const RESET_FIGURES: &str = "reset_figures";
/// `list_figures`.
pub const LIST_FIGURES: &str = "list_figures";
/// `check_figures`.
pub const CHECK_FIGURES: &str = "check_figures";

/// A figures file year's one reserved key: the built-in revision each changed figure was changed against (§8.2, #118).
const REVISIONS: &str = "revisions";

/// Which pack's figures: the pack itself, or the one a household plans under.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetArgs {
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    household: Option<String>,
    #[serde(default)]
    tax_year: Option<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetArgs {
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    household: Option<String>,
    tax_year: i32,
    figures: Map<String, Value>,
}

fn pack_of(session: &Session, pack_id: Option<String>, household: Option<String>) -> Result<String, OpError> {
    match (pack_id, household) {
        (Some(p), None) => Ok(p),
        (None, Some(h)) => Ok(session.household(&h)?.jurisdiction.pack),
        _ => Err(OpError::BadArgs("give `pack` or `household`, one of them".to_owned())),
    }
}

/// `get_figures`: for each tax year with built-in figures (or the one asked for): the built-in figures, the user's
/// changes, the figures a run uses and whether they differ from the built-in ones, with the sources; for each figure,
/// its label and unit, how it moves in later years and whether it may be changed (`info`, #117, #224), also for each
/// figure a scheduled change names; then how years after the last one are filled and the law already made for them
/// (§6.4). Warnings are the pack's, such as a change made against an older
/// revision of the built-in year (§8.2).
pub fn get_figures(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let GetArgs { pack: pack_id, household, tax_year } = parse(args)?;
    let pack_id = pack_of(session, pack_id, household)?;
    let jurisdiction = pack(&pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.clone()))?;
    let source = jurisdiction.figures();
    let files = session.figures_files(&pack_id)?;
    let (timeline, found) = packs::figures(jurisdiction, &files).map_err(OpError::Invalid)?;
    // Only the values: the revision each was changed against is the file's, and reaches the user through the pack's
    // revised warnings (#118).
    let changes_of = |year: i32| -> Option<Value> {
        let file = files.iter().find(|f| f.tax_year == year)?;
        let mut year = serde_json::from_str::<Value>(&file.text).ok()?.get("years")?.get(year.to_string()).cloned()?;
        year.as_object_mut().map(|y| y.remove(REVISIONS));
        Some(year)
    };
    let wanted = |year: &i32| tax_year.is_none_or(|t| t == *year);
    if let Some(t) = tax_year
        && !timeline.known.contains_key(&t)
    {
        return Err(OpError::BadArgs(format!(
            "the pack {pack_id:?} has no built-in figures for the tax year starting in {t}; its years are: {}",
            join(source.built_in_years())
        )));
    }
    let years: Vec<Value> = timeline
        .known
        .iter()
        .filter(|(year, _)| wanted(year))
        .map(|(year, effective)| {
            let built = source.built_in(*year);
            json!({
                "tax_year": year,
                "label": jurisdiction.tax_year_label(*year),
                "revision": built.as_ref().map(|b| b.revision),
                "built_in": built.as_ref().map(|b| &b.data),
                "changes": changes_of(*year),
                "effective": &effective.data,
                "edited": built.as_ref().is_some_and(|b| b.data != effective.data),
                "sources": &effective.sources,
            })
        })
        .collect();
    // Each figure's label and unit, how it moves in later years, and whether it may be changed (#117, #224): the pack's,
    // or null for a figure the pack does not describe. It covers the figures of the years shown and every figure a
    // scheduled change names, by the name the change gives, so each scheduled change can be labelled.
    let info: BTreeMap<&String, Option<FigureInfo>> = timeline
        .known
        .iter()
        .filter(|(year, _)| wanted(year))
        .filter_map(|(_, effective)| effective.data.0.as_object())
        .flat_map(|figures| figures.keys())
        .chain(timeline.scheduled.iter().map(|change| &change.figure))
        .map(|id| (id, source.figure_info(id)))
        .collect();
    let result = json!({
        "pack": pack_id,
        "years": years,
        "info": info,
        "edited": timeline.edited,
        "later_years": timeline.later_years,
        "scheduled": &timeline.scheduled,
    });
    Ok(with_warnings(result, found.iter().map(OpWarning::from).collect()))
}

fn join(years: &[i32]) -> String {
    years.iter().map(i32::to_string).collect::<Vec<_>>().join(", ")
}

/// `set_figures`: sets, or with `null` clears, the user's change to figures of one tax year. A year whose last change
/// is cleared has no file. Each figure set is recorded against the built-in year's current revision, and a figure
/// cleared loses its revision; the year's other figures keep theirs (§8.2, #118). `changes` gives the year's values,
/// without the revisions. A value for a
/// figure the pack says may not be changed, such as one it derives from others, is `figure_not_editable` (#117). The
/// pack's other refusals come back as `invalid_plan` with the pack's own codes; nothing changes then.
pub fn set_figures(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let SetArgs { pack: pack_id, household, tax_year, figures } = parse(args)?;
    let pack_id = pack_of(session, pack_id, household)?;
    let jurisdiction = pack(&pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.clone()))?;
    if figures.is_empty() || figures.contains_key(REVISIONS) {
        return Err(OpError::BadArgs(
            "`figures` names the figures to set (a value) or clear (null), and not `revisions`, which records the \
             built-in revisions"
                .to_owned(),
        ));
    }
    // Clearing (null) is always allowed: it can only take the figure back to the built-in value.
    if let Some(id) = figures.iter().find_map(|(id, value)| {
        let locked = !value.is_null() && jurisdiction.figures().figure_info(id).is_some_and(|info| !info.editable);
        locked.then_some(id)
    }) {
        return Err(OpError::NotEditable { pack: pack_id, figure: id.clone() });
    }
    // A year with no built-in figures has no revision; the pack's check then refuses it with `figures_year_unknown`.
    let revision = jurisdiction.figures().built_in(tax_year).map_or(0, |b| b.revision);
    let year_key = tax_year.to_string();
    let mut changed = Value::Null;
    let warnings = session.edit_figures(SET_FIGURES, &pack_id, tax_year, |file| {
        let mut years =
            file.as_ref().and_then(|f| f.get("years")).and_then(Value::as_object).cloned().unwrap_or_default();
        let mut year = years.remove(&year_key).and_then(|y| y.as_object().cloned()).unwrap_or_default();
        let mut revisions = year.remove(REVISIONS).and_then(|r| r.as_object().cloned()).unwrap_or_default();
        // Only the figures named change their revision: each other figure keeps the one it was changed against, so the
        // pack still warns when that one is older (§8.2, #118).
        for (id, value) in &figures {
            if value.is_null() {
                year.remove(id);
                revisions.remove(id);
            } else {
                year.insert(id.clone(), value.clone());
                revisions.insert(id.clone(), json!(revision));
            }
        }
        if year.is_empty() {
            // Nothing is changed any more: the year has no file.
            return Ok(if years.is_empty() { None } else { Some(json!({ "years": years })) });
        }
        changed = Value::Object(year.clone());
        year.insert(REVISIONS.to_owned(), Value::Object(revisions));
        years.insert(year_key.clone(), Value::Object(year));
        Ok(Some(json!({ "years": years })))
    })?;
    Ok(with_warnings(json!({ "pack": pack_id, "tax_year": tax_year, "changes": changed }), warnings))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetArgs {
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    household: Option<String>,
    tax_year: i32,
    #[serde(default)]
    figures: Option<Vec<String>>,
    #[serde(default)]
    confirm: bool,
}

/// The year's file without the changes to `ids` (all of them when `None`), and the ids cleared. A year with no change
/// left has no file.
fn without(file: Option<&Value>, year_key: &str, ids: Option<&[String]>) -> (Option<Value>, Vec<String>) {
    let mut years = file.and_then(|f| f.get("years")).and_then(Value::as_object).cloned().unwrap_or_default();
    let Some(mut year) = years.remove(year_key).and_then(|y| y.as_object().cloned()) else {
        return (file.cloned(), Vec::new());
    };
    let doomed: Vec<String> =
        year.keys().filter(|k| *k != REVISIONS && ids.is_none_or(|ids| ids.contains(k))).cloned().collect();
    // A figure cleared loses its revision too, as does a revision left for a named figure the year no longer changes;
    // the others keep theirs (#118).
    let revisions = year.get_mut(REVISIONS).and_then(Value::as_object_mut);
    if let Some(revisions) = revisions {
        doomed.iter().chain(ids.into_iter().flatten()).for_each(|k| {
            revisions.remove(k);
        });
    }
    doomed.iter().for_each(|k| {
        year.remove(k);
    });
    if year.keys().all(|k| k == REVISIONS) {
        let rest = if years.is_empty() { None } else { Some(json!({ "years": years })) };
        return (rest, doomed);
    }
    years.insert(year_key.to_owned(), Value::Object(year));
    (Some(json!({ "years": years })), doomed)
}

/// `reset_figures`: clears the user's change to the named figures of one tax year, or to all of them when `figures` is
/// left out (§9.4: destructive). Without `confirm: true` nothing is changed and the result lists what would be
/// cleared; with it, the change is one journalled edit like `set_figures`. A figure cleared loses its revision; what
/// stays keeps the revision it was changed against.
pub fn reset_figures(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let ResetArgs { pack: pack_id, household, tax_year, figures, confirm } = parse(args)?;
    let pack_id = pack_of(session, pack_id, household)?;
    let year_key = tax_year.to_string();
    if !confirm {
        pack(&pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.clone()))?;
        let files = session.figures_files(&pack_id)?;
        let file: Option<Value> =
            files.iter().find(|f| f.tax_year == tax_year).and_then(|f| serde_json::from_str(&f.text).ok());
        let (_, cleared) = without(file.as_ref(), &year_key, figures.as_deref());
        return Ok(json!({
            "preview": true,
            "pack": pack_id, "tax_year": tax_year, "clear": cleared,
            "next": "Nothing was changed. Ask the user, then call again with `confirm: true`; it can be undone with `undo`.",
        }));
    }
    let mut cleared = Vec::new();
    let warnings = session.edit_figures(RESET_FIGURES, &pack_id, tax_year, |file| {
        let (rest, gone) = without(file.as_ref(), &year_key, figures.as_deref());
        cleared = gone;
        Ok(rest)
    })?;
    Ok(with_warnings(json!({ "pack": pack_id, "tax_year": tax_year, "cleared": cleared.len() }), warnings))
}

/// What a pack's years and the figures files for it say: `(tax_year, built-in revision, the oldest revision among the
/// year's changed figures if the year has changes)` (#118).
fn year_rows(jurisdiction: &dyn Jurisdiction, files: &[FiguresFile]) -> Vec<(i32, u32, Option<u64>)> {
    let source = jurisdiction.figures();
    source
        .built_in_years()
        .iter()
        .filter_map(|year| {
            let built = source.built_in(*year)?;
            let stored = files
                .iter()
                .find(|f| f.tax_year == *year)
                .and_then(|f| serde_json::from_str::<Value>(&f.text).ok())
                .and_then(|v| {
                    v.get("years")?
                        .get(year.to_string())?
                        .get(REVISIONS)?
                        .as_object()?
                        .values()
                        .filter_map(Value::as_u64)
                        .min()
                });
            let changed = files.iter().any(|f| f.tax_year == *year);
            Some((*year, built.revision, if changed { Some(stored.unwrap_or(0)) } else { None }))
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfPack {
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    household: Option<String>,
}

/// `list_figures`: the pack's tax years with their built-in revisions, and which have changes by the user, with the
/// oldest revision among each year's changed figures (`changes_revision`, #118).
pub fn list_figures(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfPack { pack: pack_id, household } = parse(args)?;
    let pack_id = pack_of(session, pack_id, household)?;
    let jurisdiction = pack(&pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.clone()))?;
    let files = session.figures_files(&pack_id)?;
    let years: Vec<Value> = year_rows(jurisdiction, &files)
        .into_iter()
        .map(|(year, revision, user)| {
            json!({
                "tax_year": year,
                "label": jurisdiction.tax_year_label(year),
                "revision": revision,
                "edited": user.is_some(),
                "changes_revision": user,
            })
        })
        .collect();
    Ok(json!({ "pack": pack_id, "years": years, "later_years": jurisdiction.figures().later_years() }))
}

/// A figures file to check (#135): its name, to name it by, and its text. The caller reads it; ops never opens a path.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileToCheck {
    name: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckArgs {
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    household: Option<String>,
    #[serde(default)]
    file: Option<FileToCheck>,
}

/// The pack and tax year a figures file's name gives, when it is named as a user's figures file is
/// (`<pack>-<year>.yaml`, the year in digits with no leading zero) for a pack this build has.
fn named_by(name: &str) -> Option<(&str, i32)> {
    let (pack_id, year) = name.strip_suffix(".yaml")?.rsplit_once('-')?;
    if year.is_empty() || year.starts_with('0') || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    pack(pack_id)?;
    Some((pack_id, year.parse().ok()?))
}

/// The issue a figures file that does not read gives: a parse error is a problem in the file, reported as one, not as
/// a failure of the operation (#135).
fn unreadable(name: &str, error: &StoreError) -> Issue {
    let at = match error {
        StoreError::Parse { yaml_path, .. } if yaml_path != "." => yaml_path.as_str(),
        _ => "",
    };
    Issue {
        code: "figures_file_unreadable".to_owned(),
        path: packs::located(name, at),
        message: error.to_string(),
        citation: None,
    }
}

/// The pack a file to check is for, and the file as the figures files of the data folder are given to the pack. A
/// file named `<pack>-<year>.yaml` is read as that year's file in the data folder would be, so it gives the same
/// issues. A file with another name may change any years: each is read as its own year's file.
fn file_to_check(given: Option<String>, file: FileToCheck) -> Result<(String, Vec<FiguresFile>), OpError> {
    let FileToCheck { name, text } = file;
    let base = Path::new(&name).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let named = named_by(&base);
    let pack_id = match (given, named) {
        (Some(given), Some((named, _))) if given != named => {
            return Err(OpError::PackMismatch { pack: given, named: named.to_owned(), file: base.clone() });
        }
        (Some(given), _) => given,
        (None, Some((named, _))) => named.to_owned(),
        (None, None) => {
            return Err(OpError::BadArgs(format!(
                "give `pack`: the file {base:?} is not named `<pack>-<year>.yaml`, so its name does not give its pack"
            )));
        }
    };
    let jurisdiction = pack(&pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.clone()))?;
    let path = PathBuf::from(&base);
    let decoded = decode_figures(&text, &path).map_err(|e| OpError::Invalid(vec![unreadable(&base, &e)]))?;
    if let Some((_, tax_year)) = named {
        return Ok((pack_id, vec![FiguresFile { tax_year, path, text: decoded }]));
    }
    let parsed = jurisdiction.figures().parse_overrides(&decoded).map_err(|found| {
        OpError::Invalid(
            found.into_iter().map(|issue| Issue { path: packs::located(&base, &issue.path), ..issue }).collect(),
        )
    })?;
    let files = parsed
        .years
        .into_iter()
        .map(|(tax_year, changes)| FiguresFile {
            tax_year,
            path: path.clone(),
            text: json!({ "years": { tax_year.to_string(): changes } }).to_string(),
        })
        .collect();
    Ok((pack_id, files))
}

/// `check_figures`: for each tax year the user has changes for, the oldest revision among its changed figures
/// (`changes_revision`) and whether any was changed against an older revision of the built-in year (`older`; §8.2,
/// #118), with the pack's own warnings (`<pack>.figures_revised`, one per figure that now differs in both). Problems
/// in the files come back as `invalid_plan`. Given a `file` (its name and text, #135), the same for that file in place
/// of the user's: its problems, a parse error among them, are issues named by the file's name.
pub fn check_figures(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let CheckArgs { pack: pack_id, household, file } = parse(args)?;
    let (pack_id, files) = match file {
        Some(_) if household.is_some() => {
            return Err(OpError::BadArgs(
                "give `file` or `household`, not both: a file is checked against `pack`, or the pack its name gives"
                    .to_owned(),
            ));
        }
        Some(file) => file_to_check(pack_id, file)?,
        None => {
            let pack_id = pack_of(session, pack_id, household)?;
            pack(&pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.clone()))?;
            let files = session.figures_files(&pack_id)?;
            (pack_id, files)
        }
    };
    let jurisdiction = pack(&pack_id).ok_or_else(|| OpError::UnknownPack(pack_id.clone()))?;
    let (_, found) = packs::figures(jurisdiction, &files).map_err(OpError::Invalid)?;
    let years: Vec<Value> = year_rows(jurisdiction, &files)
        .into_iter()
        .filter_map(|(year, revision, user)| {
            let user = user?;
            Some(json!({
                "tax_year": year, "built_in_revision": revision, "changes_revision": user,
                "older": user < u64::from(revision),
            }))
        })
        .collect();
    Ok(with_warnings(json!({ "pack": pack_id, "years": years }), found.iter().map(OpWarning::from).collect()))
}

/// The schema of `get_figures`.
pub fn get_figures_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "pack": {"type": "string", "description": "The pack's id; give this or `household`."},
            "household": {"type": "string", "description": "A household's id: its pack's figures."},
            "tax_year": {"type": "integer", "description": "The year the tax year starts in; every year when left out."}
        }
    })
}

/// The schema of `set_figures`.
pub fn set_figures_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["tax_year", "figures"],
        "properties": {
            "pack": {"type": "string", "description": "The pack's id; give this or `household`."},
            "household": {"type": "string", "description": "A household's id: its pack's figures."},
            "tax_year": {"type": "integer", "description": "The year the tax year starts in; it must have built-in figures."},
            "figures": {
                "type": "object",
                "description": "Each figure's id and the value to use for it, or null to go back to the built-in one. Only figures the pack has, and not those whose `info` in get_figures is not editable, such as one the pack derives from others (refused with `figure_not_editable`)."
            }
        }
    })
}

/// The schema of `list_figures`.
pub fn of_pack_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "pack": {"type": "string", "description": "The pack's id; give this or `household`."},
            "household": {"type": "string", "description": "A household's id: its pack's figures."}
        }
    })
}

/// The schema of `check_figures`.
pub fn check_figures_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "pack": {"type": "string", "description": "The pack's id; give this or `household`. With `file`, needed unless the file's name is `<pack>-<year>.yaml`; a pack other than the one the name gives is refused with `figures_pack_mismatch`."},
            "household": {"type": "string", "description": "A household's id: its pack's figures. Not with `file`."},
            "file": {
                "type": "object", "additionalProperties": false, "required": ["name", "text"],
                "description": "A figures file to check in place of the user's changes: its name and its text, as the figures files of the data folder hold. Its problems, a file that does not read among them, are `invalid_plan` issues named by `name`. A file named `<pack>-<year>.yaml` changes only that year, as in the data folder.",
                "properties": {
                    "name": {"type": "string", "description": "The file's name, which the issues give."},
                    "text": {"type": "string", "description": "The file's text."}
                }
            }
        }
    })
}

/// The schema of `reset_figures`.
pub fn reset_figures_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["tax_year"],
        "properties": {
            "pack": {"type": "string", "description": "The pack's id; give this or `household`."},
            "household": {"type": "string", "description": "A household's id: its pack's figures."},
            "tax_year": {"type": "integer", "description": "The year the tax year starts in."},
            "figures": {"type": "array", "items": {"type": "string"}, "description": "The figures to go back to the built-in values; all of the year's changes when left out."},
            "confirm": {"type": "boolean", "description": "Leave out to preview: nothing is changed and the result lists what would be cleared. Pass true to clear, after asking the user. Destructive; it can be undone with `undo`."}
        }
    })
}
