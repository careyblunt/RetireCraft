//! Destructive operations and their preview tokens (docs/07 §9.4, R12).
//!
//! An operation that removes something previews unless it is told to apply: the preview changes nothing and says what it
//! would change. The preview carries a token, so a later run, with nothing kept in memory, can apply exactly that
//! change. The token is a hash of the operation, its arguments, the preview and the files the preview read: the
//! household's file, and a pack's figures files when the preview names a pack. It stops working if the change or any of
//! those files has changed. The MCP server's tools use the same functions.

use std::path::Path;

use retirecraft_ops::OpError;
use retirecraft_store::{FileHash, Store};
use serde_json::Value;

/// The key a preview carries its token under.
pub const TOKEN_KEY: &str = "preview_token";

/// Whether `op` is destructive (§9.4): it previews unless told to apply.
pub fn is_destructive(op: &str) -> bool {
    op.starts_with("delete_") || op.starts_with("remove_") || op == "reset_figures" || op == "restore_snapshot"
}

/// Whether `result` is an operation's preview: it changed nothing.
pub fn is_preview(result: &Value) -> bool {
    result.get("preview").and_then(Value::as_bool) == Some(true)
}

/// The data root the operations of this run read, as `Session::open` finds it.
///
/// # Errors
/// No data root can be found.
pub fn store(data_dir: Option<&Path>) -> Result<Store, OpError> {
    Ok(Store::locate(data_dir)?)
}

/// `args` as the preview was asked for: without `confirm`.
pub fn without_confirm(args: &Value) -> Value {
    match args {
        Value::Object(map) => Value::Object(map.iter().filter(|(k, _)| *k != "confirm").map(clone_pair).collect()),
        other => other.clone(),
    }
}

fn clone_pair((k, v): (&String, &Value)) -> (String, Value) {
    (k.clone(), v.clone())
}

/// The token for the preview `preview` of `op` with `args` (without `confirm`), against the files as they are now.
///
/// # Errors
/// The household's file or the figures files cannot be read.
pub fn issue(store: &Store, op: &str, args: &Value, preview: &Value) -> Result<String, OpError> {
    let mut state = String::new();
    if let Some(id) = args.get("household").and_then(Value::as_str) {
        state.push_str("household:");
        state.push_str(store.load(id)?.hash.as_str());
        state.push('\n');
    }
    if let Some(pack) = preview.get("pack").and_then(Value::as_str) {
        for file in store.figures_files(pack)? {
            state.push_str(&format!("figures:{}:{}\n", file.tax_year, FileHash::of(file.text.as_bytes()).as_str()));
        }
    }
    let mut bytes = Vec::new();
    for part in [
        "retirecraft-preview-token/1",
        op,
        &serde_json::to_string(args).map_err(internal)?,
        &serde_json::to_string(preview).map_err(internal)?,
        &state,
    ] {
        bytes.extend_from_slice(part.as_bytes());
        bytes.push(0);
    }
    Ok(FileHash::of(&bytes).as_str().to_owned())
}

fn internal(e: serde_json::Error) -> OpError {
    OpError::Internal(format!("a preview could not be written as JSON: {e}"))
}
