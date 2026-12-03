//! Running one request through the registry, the way every subcommand and `call` does (docs/07 §9.3).
//!
//! A run makes a session over the data folder, calls the operation with `retirecraft_ops::call`, and, when the
//! operation changed a household, saves it before the process ends: each run is its own session, so an unsaved change
//! would be lost. A destructive operation previews unless it is applied ([`crate::token`]).

use retirecraft_ops::Session;
use serde_json::{Value, json};

use crate::cli::Apply;
use crate::error::CliError;
use crate::request::Request;
use crate::token;

/// Runs `request` and gives the operation's result, with `saved`, `figures` and any not-saved `warnings`
/// lifted in when the run saved something, and `preview_token` added to a preview.
///
/// # Errors
/// The operation's failure, or the CLI's own refusal.
pub fn run(request: Request) -> Result<Value, CliError> {
    let Request { op, args, data_dir, apply } = request;
    let session = Session::open(data_dir.as_deref())?;
    let destructive = token::is_destructive(&op);
    let applying = apply.confirm || apply.token.is_some();
    if applying && !destructive && retirecraft_ops::find(&op).is_some() {
        return Err(CliError::Usage(format!("`{op}` is not destructive: it takes neither --confirm nor --token")));
    }
    let mut result = if destructive {
        destructive_run(&session, &op, args, data_dir.as_deref(), &apply)?
    } else {
        retirecraft_ops::call(&session, &op, args)?
    };
    // `save` is the one operation that writes by itself, and leaves nothing unsaved.
    if op != retirecraft_ops::history::SAVE && session.is_dirty() {
        let saved = retirecraft_ops::call(&session, retirecraft_ops::history::SAVE, json!({}))?;
        merge_saved(&mut result, saved);
    }
    Ok(result)
}

fn destructive_run(
    session: &Session,
    op: &str,
    args: Value,
    data_dir: Option<&std::path::Path>,
    apply: &Apply,
) -> Result<Value, CliError> {
    let confirmed = args.get("confirm").and_then(Value::as_bool) == Some(true);
    if apply.token.is_some() && confirmed {
        return Err(CliError::Usage("`confirm` in the arguments and --token cannot both be given".to_owned()));
    }
    if apply.confirm || confirmed {
        return Ok(retirecraft_ops::call(session, op, with_confirm(args))?);
    }
    let preview_args = token::without_confirm(&args);
    let preview = retirecraft_ops::call(session, op, args)?;
    let store = token::store(data_dir)?;
    let Some(given) = &apply.token else {
        let mut preview = preview;
        if token::is_preview(&preview) {
            let issued = token::issue(&store, op, &preview_args, &preview)?;
            token::announce(&mut preview, &issued, token::Surface::Cli);
        }
        return Ok(preview);
    };
    if !token::is_preview(&preview) {
        return Err(CliError::NoPreview);
    }
    if token::issue(&store, op, &preview_args, &preview)? != *given {
        return Err(CliError::PreviewChanged);
    }
    Ok(retirecraft_ops::call(session, op, with_confirm(preview_args))?)
}

fn with_confirm(args: Value) -> Value {
    match args {
        Value::Object(mut map) => {
            map.insert("confirm".to_owned(), Value::Bool(true));
            Value::Object(map)
        }
        other => other,
    }
}

/// Puts what `save` reports into `result` at its own level: `saved`, `figures`, and the not-saved `warnings` beside the
/// operation's own.
fn merge_saved(result: &mut Value, saved: Value) {
    let (Value::Object(map), Value::Object(saved)) = (result, saved) else { return };
    let mut nested = serde_json::Map::new();
    for (key, value) in saved {
        if key == "warnings" {
            if let (Some(Value::Array(own)), Value::Array(more)) = (map.get_mut("warnings"), &value) {
                own.extend(more.iter().cloned());
                continue;
            }
        }
        // What the operation itself returned under that name is not overwritten: the save goes under `save`.
        if map.contains_key(&key) && key != "warnings" {
            nested.insert(key, value);
        } else {
            map.insert(key, value);
        }
    }
    if !nested.is_empty() {
        map.insert("save".to_owned(), Value::Object(nested));
    }
}
