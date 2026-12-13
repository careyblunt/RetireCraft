//! The app group and the exports (docs/07 §9.2): `about`, `updates`, and the three `export_*` entries.
//!
//! The exports and the update check are not built yet. Each says so, with the code `not_yet`, and does nothing: an
//! empty file or an empty answer would look like success (rule 15). RetireCraft makes no network request of its own
//! until the update check is built, and then only that one, when asked (R16).

use retirecraft_core::ENGINE_VERSION;
use serde_json::{Value, json};

use crate::error::OpError;
use crate::packs::{packs, refused};
use crate::project::RunControl;
use crate::session::Session;

/// `about`.
pub const ABOUT: &str = "about";
/// `updates`.
pub const UPDATES: &str = "updates";
/// `export_csv`.
pub const EXPORT_CSV: &str = "export_csv";
/// `export_report`.
pub const EXPORT_REPORT: &str = "export_report";
/// `export_household`.
pub const EXPORT_HOUSEHOLD: &str = "export_household";

/// `about`: this build's version and engine version, each pack with its figure years and how later years are filled,
/// and each pack the build has but refused (`refused_packs`), with the core's problems.
pub fn about(_: &Session, _: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let packs: Vec<Value> = packs()
        .map(|p| {
            let figures = p.figures();
            json!({
                "id": p.id(),
                "figure_years": figures.built_in_years(),
                "later_years": figures.later_years(),
            })
        })
        .collect();
    // A pack the build has but the core refused is listed apart, with why, rather than left out (rule 15, #428).
    let refused: Vec<Value> = refused()
        .iter()
        .map(|r| {
            let issues: Vec<Value> =
                r.issues.iter().map(|i| json!({ "code": i.code, "path": i.path, "message": i.message })).collect();
            json!({ "id": r.id, "issues": issues })
        })
        .collect();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "engine_version": ENGINE_VERSION,
        "packs": packs,
        "refused_packs": refused,
    }))
}

/// `updates`: not built yet.
pub fn updates(_: &Session, _: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    Err(OpError::NotYet {
        op: UPDATES,
        until: "the update check is not built, and RetireCraft makes no network request until it is",
    })
}

/// `export_csv`: not built yet (M4).
pub fn export_csv(_: &Session, _: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    Err(OpError::NotYet { op: EXPORT_CSV, until: "exports arrive in milestone M4" })
}

/// `export_report`: not built yet (M4).
pub fn export_report(_: &Session, _: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    Err(OpError::NotYet { op: EXPORT_REPORT, until: "exports arrive in milestone M4" })
}

/// `export_household`: not built yet (M4).
pub fn export_household(_: &Session, _: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    Err(OpError::NotYet { op: EXPORT_HOUSEHOLD, until: "exports arrive in milestone M4" })
}

/// The schema of an operation that is not built yet: it takes no arguments until it is.
pub fn not_yet_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {}})
}
