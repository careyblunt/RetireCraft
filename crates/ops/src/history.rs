//! `undo`, `redo` and `save` (docs/07 §9.1): the journal's two replays and the write to the data root.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::OpError;
use crate::project::RunControl;
use crate::session::Session;

/// `undo`.
pub const UNDO: &str = "undo";
/// `redo`.
pub const REDO: &str = "redo";
/// `save`.
pub const SAVE: &str = "save";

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
    let saved = session.save(args.household.as_deref())?;
    let saved: Vec<Value> = saved
        .into_iter()
        .map(|s| json!({ "household": s.household, "written": s.written, "warnings": s.warnings }))
        .collect();
    // Saving everything also writes the figures files changed in the session (§8.1); saving one household does not.
    let figures: Vec<Value> = if args.household.is_none() {
        session
            .save_figures()?
            .into_iter()
            .map(|f| json!({ "pack": f.pack, "tax_year": f.tax_year, "exists": f.exists }))
            .collect()
    } else {
        Vec::new()
    };
    Ok(if figures.is_empty() { json!({ "saved": saved }) } else { json!({ "saved": saved, "figures": figures }) })
}

/// The schema of `undo` and `redo`.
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
