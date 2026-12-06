//! `undo`, `redo` and `save` (docs/07 §9.1): the journal's two replays and the write to the data root; and
//! `session_status`, which reads what is unsaved and what the journal can replay.

use std::path::Path;

use retirecraft_store::SaveNote;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{OpError, SaveFailure};
use crate::project::RunControl;
use crate::session::Session;
use crate::warning::{OpWarning, with_warnings};

/// `undo`.
pub const UNDO: &str = "undo";
/// `redo`.
pub const REDO: &str = "redo";
/// `save`.
pub const SAVE: &str = "save";
/// `session_status`.
pub const SESSION_STATUS: &str = "session_status";

fn none(args: &Value) -> Result<(), OpError> {
    match args {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(OpError::BadArgs("this operation takes no arguments".to_owned())),
    }
}

fn replayed(r: crate::session::Replayed) -> Value {
    match r.figures {
        Some((pack, tax_year)) => json!({ "operation": r.op, "figures": {"pack": pack, "tax_year": tax_year} }),
        None => json!({ "operation": r.op, "household": r.household }),
    }
}

/// `undo`: puts back the household as it was before the latest change.
pub fn undo(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    none(&args)?;
    session.undo().map(replayed)
}

/// `redo`: reapplies the change last undone.
pub fn redo(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    none(&args)?;
    session.redo().map(replayed)
}

/// `session_status`: the households and figures years with unsaved changes, and whether there is a change to undo and
/// one to redo, each with the label `undo` or `redo` would give it.
pub fn session_status(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    none(&args)?;
    let status = session.status();
    let figures: Vec<Value> =
        status.figures.into_iter().map(|(pack, tax_year)| json!({"pack": pack, "tax_year": tax_year})).collect();
    let mut result = serde_json::Map::new();
    result.insert("dirty".to_owned(), json!({"households": status.households, "figures": figures}));
    result.insert("can_undo".to_owned(), Value::Bool(status.undo.is_some()));
    result.insert("can_redo".to_owned(), Value::Bool(status.redo.is_some()));
    if let Some(undo) = status.undo {
        result.insert("undo_label".to_owned(), replayed(undo));
    }
    if let Some(redo) = status.redo {
        result.insert("redo_label".to_owned(), replayed(redo));
    }
    Ok(Value::Object(result))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveArgs {
    #[serde(default)]
    household: Option<String>,
}

/// `save`: writes the household, or every household with unsaved changes and every figures file changed, to the data
/// root.
pub fn save(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let args: SaveArgs = if args.is_null() {
        SaveArgs { household: None }
    } else {
        serde_json::from_value(args).map_err(|e| OpError::BadArgs(e.to_string()))?
    };
    // Households and figures files are each tried in full, and what is written stays written. When something fails
    // after something else was saved, the result lists what was saved and carries a warning per kind of failure
    // (`household_not_saved`, `figures_not_saved`). When nothing was saved, the error has the first failure's code and
    // names every failure.
    let (saved, mut household_failures) = session.save_partly(args.household.as_deref())?;
    // What went wrong without stopping a household's save goes in the result's own `warnings`, naming the household
    // and the path in the data root (#110).
    let root = session.store().ok().map(|store| store.root().to_path_buf());
    let mut warnings: Vec<OpWarning> = saved
        .iter()
        .flat_map(|s| s.warnings.iter().map(|note| save_note(&s.household, note, root.as_deref())))
        .collect();
    let saved: Vec<Value> =
        saved.into_iter().map(|s| json!({ "household": s.household, "written": s.written })).collect();
    // Saving everything also writes the figures files changed in the session (§8.1); saving one household does not.
    let (figures, mut figures_failures) =
        if args.household.is_none() { session.save_figures_partly() } else { (Vec::new(), Vec::new()) };
    let figures: Vec<Value> =
        figures.into_iter().map(|f| json!({ "pack": f.pack, "tax_year": f.tax_year, "exists": f.exists })).collect();
    if saved.is_empty() && figures.is_empty() {
        // The error is the first failure's, and names every failure of both kinds (#250).
        let mut failures = household_failures
            .drain(..)
            .map(|f| SaveFailure::Household { household: f.household, error: f.error })
            .chain(figures_failures.drain(..).map(|f| SaveFailure::Figures {
                pack: f.pack,
                tax_year: f.tax_year,
                error: f.error,
            }));
        if let Some(first) = failures.next() {
            return Err(OpError::NotSaved { first: Box::new(first), rest: failures.collect() });
        }
    }
    if let Some(first) = household_failures.first() {
        let failed: Vec<Value> =
            household_failures.iter().map(|f| json!({ "household": f.household, "code": f.error.code() })).collect();
        warnings.push(
            OpWarning::new(
                "household_not_saved",
                format!("Not every household was saved ({}); what is listed was saved.", first.error),
            )
            .with_data(json!({ "code": first.error.code(), "failed": failed })),
        );
    }
    if let Some(first) = figures_failures.first() {
        let failed: Vec<Value> = figures_failures
            .iter()
            .map(|f| json!({ "pack": f.pack, "tax_year": f.tax_year, "code": f.error.code() }))
            .collect();
        warnings.push(
            OpWarning::new(
                "figures_not_saved",
                format!("The changes to figures were not all saved ({}); what is listed was saved.", first.error),
            )
            .with_data(json!({ "code": first.error.code(), "failed": failed })),
        );
    }
    let result =
        if figures.is_empty() { json!({ "saved": saved }) } else { json!({ "saved": saved, "figures": figures }) };
    Ok(with_warnings(result, warnings))
}

/// A note of a household's save as a warning: `{household, file}`, the file relative to the data root.
fn save_note(household: &str, note: &SaveNote, root: Option<&Path>) -> OpWarning {
    let path = note.path();
    let file = root.and_then(|root| path.strip_prefix(root).ok()).unwrap_or(path);
    let file = file.to_string_lossy().replace('\\', "/");
    let message = match note {
        SaveNote::SnapshotNotRemoved { .. } => {
            format!("An old snapshot of the household could not be removed: {file}.")
        }
        SaveNote::StagingNotSwept { .. } => format!("Files an interrupted save left could not be removed from {file}."),
    };
    OpWarning::new(note.code(), message).with_data(json!({ "household": household, "file": file }))
}

/// The schema of `undo`, `redo` and `session_status`.
pub fn empty_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {}})
}

/// The schema of `save`.
pub fn save_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "household": {"type": "string", "description": "The household to save; every household with unsaved changes when left out."}
        }
    })
}
