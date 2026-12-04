//! Destructive operations and their preview tokens (docs/07 §9.4, R12).
//!
//! An operation that removes something previews unless it is told to apply: the preview changes nothing and says what it
//! would change. The preview carries a token, so a later run, with nothing kept in memory, can apply exactly that
//! change. The token is a hash of the operation, its arguments, the preview and the files the preview read: the
//! household's file, and a pack's figures files when the preview names a pack. It stops working if the change or any of
//! those files has changed. The MCP server's tools use the same functions.
//!
//! Constraints for the MCP server (#90): the token is unkeyed, a plain hash that anyone who can read the files and the
//! preview can compute, so it guards against a stale change and is no proof that a person or a preview was ever shown;
//! a surface that uses a token as that proof needs one keyed with a secret. A preview's `next` text names the surface's
//! own way to apply ([`announce`]).
//!
//! The CLI binds a token to the files ([`issue`]); the MCP server, which keeps one session across calls, binds it to
//! what the session holds ([`issue_in_session`]), so an unsaved change made since the preview also makes it stale.

use std::path::Path;

use retirecraft_ops::{OpError, Session};
use retirecraft_store::{FileHash, Store};
use serde_json::{Value, json};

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
        // The bytes, not the household they decode to: a file that no longer reads can still be deleted or restored
        // over. The hash is the same as a load's.
        state.push_str(store.file_hash(id)?.as_str());
        state.push('\n');
    }
    if let Some(pack) = preview.get("pack").and_then(Value::as_str) {
        for file in store.figures_files(pack)? {
            state.push_str(&format!("figures:{}:{}\n", file.tax_year, FileHash::of(file.text.as_bytes()).as_str()));
        }
    }
    digest(op, args, preview, &state)
}

/// The token for the preview `preview` of `op` with `args` (without `confirm`), against what `session` holds now: the
/// household as the session has it, unsaved changes included, and the pack's figures as `get_figures` gives them. The
/// MCP server keeps one session across calls, so the household file on disk is not what a preview read (§9.4).
///
/// # Errors
/// The household or the figures cannot be read.
pub fn issue_in_session(session: &Session, op: &str, args: &Value, preview: &Value) -> Result<String, OpError> {
    let mut state = String::new();
    if let Some(id) = args.get("household").and_then(Value::as_str) {
        match session.household(id) {
            Ok(household) => {
                state.push_str("household:");
                // Through `serde_json::Value`, whose maps are sorted (no `preserve_order`), so the text is the same
                // for the same household whatever map types it holds.
                let canonical = serde_json::to_value(household).map_err(internal)?;
                state.push_str(&serde_json::to_string(&canonical).map_err(internal)?);
            }
            // A file that does not read as a household, which a delete or a restore can still take: bound to its
            // bytes. An id with no file at all gives the read's own error.
            Err(read) => {
                let hash = session.file_hash(id).map_err(|_| read)?;
                state.push_str("household-file:");
                state.push_str(hash.as_str());
            }
        }
        state.push('\n');
    }
    if let Some(pack) = preview.get("pack").and_then(Value::as_str) {
        let figures = retirecraft_ops::call(session, retirecraft_ops::figures::GET_FIGURES, json!({ "pack": pack }))?;
        state.push_str("figures:");
        state.push_str(&serde_json::to_string(&figures).map_err(internal)?);
        state.push('\n');
    }
    digest(op, args, preview, &state)
}

fn digest(op: &str, args: &Value, preview: &Value, state: &str) -> Result<String, OpError> {
    let mut bytes = Vec::new();
    for part in [
        "retirecraft-preview-token/1",
        op,
        &serde_json::to_string(args).map_err(internal)?,
        &serde_json::to_string(preview).map_err(internal)?,
        state,
    ] {
        bytes.extend_from_slice(part.as_bytes());
        bytes.push(0);
    }
    Ok(FileHash::of(&bytes).as_str().to_owned())
}

fn internal(e: serde_json::Error) -> OpError {
    OpError::Internal(format!("a preview could not be written as JSON: {e}"))
}

/// Where a preview is shown, which decides how it says to apply it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// The command line: `--token` and `--confirm`.
    Cli,
    /// The MCP server: the `preview_token` and `confirm` arguments.
    Mcp,
}

/// Adds `token` to the preview `preview` and rewrites its `next` text for `surface`: the registry's text names
/// `confirm: true` and `undo`, and neither is true of a run that saves when it ends.
pub fn announce(preview: &mut Value, token: &str, surface: Surface) {
    let Value::Object(map) = preview else { return };
    map.insert(TOKEN_KEY.to_owned(), Value::String(token.to_owned()));
    let next = match surface {
        Surface::Cli => format!(
            "Nothing was changed. Ask the user, then run again with `--token {token}` to apply exactly this change, or with `--confirm`. The change is saved when the command ends and cannot be undone afterwards."
        ),
        Surface::Mcp => format!(
            "Nothing was changed. Ask the user, then call again with `preview_token: {token}` to apply exactly this change, or with `confirm: true`."
        ),
    };
    map.insert("next".to_owned(), Value::String(next));
}
