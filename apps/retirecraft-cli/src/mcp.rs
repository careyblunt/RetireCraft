//! The MCP server (docs/07 §9.4): stdio JSON-RPC through `craft-mcp-server`, confined by `craft-mcp`'s roots.
//!
//! - **Tools.** Every operation of the registry is a tool of the same name, with the operation's schema as its input
//!   schema. A call runs through `retirecraft_ops::call`, so its result and its errors are the CLI's `call`'s (P7): the
//!   result is the operation's JSON, and an error carries the stable code. Text is English whatever the app's language
//!   (§9.4, R14): MCP is English by specification, so nothing here goes through the translation system.
//! - **One session.** The server holds one ops `Session` for as long as it runs, as the desktop app does (§9.1), so
//!   `undo` and `redo` work across calls, and a change reaches the data folder only through the `save` tool, except
//!   for the household operations that write a file at once ([`WRITES_AT_ONCE`]). The CLI
//!   saves at the end of each run because each run is its own session; a server that saved after every call would
//!   leave nothing for `undo` to replay. Changes not saved when the server stops are lost, and it says so on stderr.
//! - **Descriptions (R17).** The tools that return projected results carry the advice-guard sentence of §9.4, and
//!   destructive tools say to ask the user first.
//! - **Destructive tools** (§9.4, [`token::is_destructive`]) preview without `confirm: true` and add a
//!   `preview_token`; a call with that token, or with `confirm: true`, applies the change. The token is unkeyed: it
//!   checks that the change and what it read are what the preview showed, and is no proof the user saw the preview.
//! - **Paths** (§9.4, AGENTS.md rule 18). The agent paths a tool takes, `import_history`'s `path` and
//!   `check_figures`' `path` (#135), are opened here through [`Confined`] and their text handed to the operation, as
//!   `csv` and as `file` with the file's name, so the operation never opens an agent's path. The data folder is `--data-dir`, chosen by whoever starts the server. The server starts no child process
//!   (RFC-0015 §3).

use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};

use craft::mcp::roots::{Access, AccessError};
use craft::mcp_server::{Info, Options, Server, Tools};
use retirecraft_ops::{OpError, Session};
use retirecraft_store::{MAX_FILE_BYTES, StoreError, decode_history};
use serde_json::{Map, Value, json};

use crate::confine::{Confined, Refusal};
use crate::error::CliError;
use crate::token;

/// The longest request line the server reads, in bytes.
const MAX_LINE: usize = 1 << 20;

/// The advice guard, word for word (docs/07 §9.4, R17).
pub const ADVICE_GUARD: &str = "Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions.";

/// The tools that return projected results, so carry [`ADVICE_GUARD`]: the projection group, and the debt schedule,
/// which projects a debt's terms forward.
pub const PROJECTING: &[&str] = &[
    "project",
    "explain_year",
    "monte_carlo",
    "backtest",
    "compare",
    "what_if",
    "sustainable_spending",
    "debt_schedule",
];

/// The tools that change nothing, neither the session nor a file, for the client's `readOnlyHint`. A tool not named
/// here is reported as one that may change something.
const READ_ONLY: &[&str] = &[
    "list_households",
    "get_household",
    "list_snapshots",
    "project",
    "explain_year",
    "monte_carlo",
    "backtest",
    "compare",
    // Its edits change a copy that is dropped: the session and the files are as they were.
    "what_if",
    "sustainable_spending",
    "debt_schedule",
    "list_kinds",
    "list_balances",
    "list_events",
    "list_scenarios",
    "list_targets",
    "list_conversion_pairs",
    "list_milestones",
    "list_timeline",
    "get_figures",
    "list_figures",
    "check_figures",
    "import_history",
    "about",
    // These answer `not_yet` and change nothing today.
    "export_csv",
    "export_report",
    "export_household",
    "updates",
];

/// What a destructive tool's description adds when its own text does not already say it is destructive (§9.4).
const DESTRUCTIVE_NOTE: &str = "Destructive: ask the user first. Without `confirm: true` nothing is changed and the result is a preview with a `preview_token`; call again with that `preview_token` to apply exactly the previewed change, or with `confirm: true`.";

/// What a destructive tool's description adds when its own text already says to ask the user and confirm: the token.
const TOKEN_NOTE: &str = "The preview also carries a `preview_token`: calling again with it instead of `confirm` applies exactly the previewed change.";

/// The tools that change figures, so a change to figures can be named when the server stops with it unsaved.
const FIGURES_TOOLS: &[&str] = &["set_figures", "reset_figures"];

/// The tools that write the data folder at once rather than change the session (§9.2 Households): they do not wait for
/// `save`, so they don't carry [`UNSAVED_NOTE`].
const WRITES_AT_ONCE: &[&str] =
    &["create_household", "create_sample", "duplicate_household", "delete_household", "restore_snapshot"];

/// What every tool that changes the session adds: the server saves only when asked.
const UNSAVED_NOTE: &str = "The change is kept in this server's session until the `save` tool is called.";

/// What replaces "Can be cancelled." in a description: over MCP it can't be.
const NO_CANCEL_NOTE: &str = "Over MCP a run can't be cancelled once it has started.";

/// What `import_history`'s description adds: its `path` is confined.
const IMPORT_NOTE: &str =
    "`path` is read only inside the automation roots; a relative path is taken from the first write root.";

/// What `check_figures`' description adds: over MCP it also takes a confined `path`.
const CHECK_NOTE: &str = "Over MCP a figures file can be given by `path` instead of `file`: it is read only inside the automation roots; a relative path is taken from the first write root.";

/// The tools RetireCraft serves: one per operation, over one session.
#[derive(Debug)]
pub struct RetireTools {
    confined: Confined,
    data_dir: Option<PathBuf>,
    session: Option<Session>,
    tools: Vec<Value>,
    /// A figures change succeeded since the last `save` that wrote figures. Set by a figures tool, and by an `undo` or
    /// `redo` of one; an undo back to the saved figures leaves it set, so it can over-report, never under-report.
    figures_touched: bool,
}

impl RetireTools {
    /// The tools over the data folder `data_dir` (the one `Session::open` finds when `None`), with every agent path
    /// confined by `confined`.
    pub fn new(confined: Confined, data_dir: Option<PathBuf>) -> Self {
        let tools = retirecraft_ops::OPERATIONS.iter().map(definition).collect();
        Self { confined, data_dir, session: None, tools, figures_touched: false }
    }

    /// The confinement every agent path goes through.
    pub fn confined(&self) -> &Confined {
        &self.confined
    }

    /// What the session holds unsaved, or `None` when nothing is: the households by id, and `figures` when a figures
    /// change is unsaved (or, after an undo of one, may be).
    pub fn unsaved(&self) -> Option<Vec<String>> {
        let session = self.session.as_ref().filter(|s| s.is_dirty())?;
        let mut what = session.dirty_households();
        // Dirty with no household dirty can only be figures.
        if what.is_empty() || self.figures_touched {
            what.push("figures".to_owned());
        }
        Some(what)
    }

    /// Notes what a successful call did to the figures the session holds unsaved.
    fn track_figures(&mut self, name: &str, args: &Value, result: &Value) {
        let applied = !token::is_preview(result);
        let replayed = matches!(name, "undo" | "redo") && result.get("figures").is_some();
        if (FIGURES_TOOLS.contains(&name) && applied) || replayed {
            self.figures_touched = true;
        }
        // `save` with no `household` writes the figures too; a figures file it could not write is a warning.
        let figures_failed = result
            .get("warnings")
            .and_then(Value::as_array)
            .is_some_and(|w| w.iter().any(|w| w.get("code").and_then(Value::as_str) == Some("figures_not_saved")));
        if name == retirecraft_ops::history::SAVE && args.get("household").is_none_or(Value::is_null) && !figures_failed
        {
            self.figures_touched = false;
        }
    }

    /// The session, opened at the first call, so a server with no data folder still starts and each call says why it
    /// fails.
    fn session(&mut self) -> Result<Session, OpError> {
        if let Some(session) = &self.session {
            return Ok(session.clone());
        }
        let session = Session::open(self.data_dir.as_deref())?;
        self.session = Some(session.clone());
        Ok(session)
    }

    fn run(&mut self, name: &str, args: &Value) -> Result<Value, CliError> {
        let result = self.dispatch(name, args)?;
        self.track_figures(name, args, &result);
        Ok(result)
    }

    fn dispatch(&mut self, name: &str, args: &Value) -> Result<Value, CliError> {
        let session = self.session()?;
        if name == retirecraft_ops::import::IMPORT_HISTORY {
            let args = self.import_args(args)?;
            return Ok(retirecraft_ops::call(&session, name, args)?);
        }
        if name == retirecraft_ops::figures::CHECK_FIGURES {
            let args = self.check_args(args)?;
            return Ok(retirecraft_ops::call(&session, name, args)?);
        }
        if token::is_destructive(name) {
            return destructive(&session, name, args);
        }
        Ok(retirecraft_ops::call(&session, name, args.clone())?)
    }

    /// `import_history`'s arguments with the file at `path` read through the confinement and given as `csv`, so the
    /// operation never opens an agent's path (§9.4). Arguments that give `csv`, or both, go to the operation as they
    /// are, and it reads no file for them.
    fn import_args(&self, args: &Value) -> Result<Value, CliError> {
        let given = |key: &str| args.get(key).filter(|v| !v.is_null());
        let (Some(Value::String(path)), None) = (given("path"), given("csv")) else { return Ok(args.clone()) };
        let path = Path::new(path);
        let text = self.read_text(path)?;
        // Checked here too, so a refusal names the file, not the text it was handed on as.
        decode_history(&text, path).map_err(OpError::BadImport)?;
        let mut map: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
        map.remove("path");
        map.insert("csv".to_owned(), Value::String(text));
        if given("source").is_none() {
            let name = path.file_name().map_or_else(|| "history".to_owned(), |n| n.to_string_lossy().into_owned());
            map.insert("source".to_owned(), Value::String(name));
        }
        Ok(Value::Object(map))
    }

    /// `check_figures`' arguments with the figures file at `path` read through the confinement and given as `file`, its
    /// name and text, so the operation never receives a path (#135). Arguments without `path` go to the operation as
    /// they are; `path` with `file` is refused.
    fn check_args(&self, args: &Value) -> Result<Value, CliError> {
        let given = |key: &str| args.get(key).filter(|v| !v.is_null());
        let Some(path) = given("path") else { return Ok(without(args, "path")) };
        let Value::String(path) = path else {
            return Err(CliError::Usage("`path` is the figures file's path, as text".to_owned()));
        };
        if given("file").is_some() {
            return Err(CliError::Usage("give `path` or `file`, not both".to_owned()));
        }
        let path = Path::new(path);
        let file = crate::request::figures_file(path, self.read_bytes(path, OpError::Store)?)?;
        let mut map: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
        map.remove("path");
        map.insert("file".to_owned(), file);
        Ok(Value::Object(map))
    }

    /// The bytes of the file at `path`, opened through the confinement, at most one over the household reader's cap
    /// (§9.2). A path that is not a file is refused as `not_a_file` makes it.
    fn read_bytes(&self, path: &Path, not_a_file: fn(StoreError) -> OpError) -> Result<Vec<u8>, CliError> {
        let file = self.confined.open_read(path).map_err(|refusal| self.unreadable(path, refusal, not_a_file))?;
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|source| OpError::Store(StoreError::Io { path: path.to_path_buf(), source }))?;
        Ok(bytes)
    }

    /// The text of the file at `path`, opened through the confinement, with the household reader's cap (§9.2).
    fn read_text(&self, path: &Path) -> Result<String, CliError> {
        let bytes = self.read_bytes(path, OpError::BadImport)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
            let too_large = StoreError::TooLarge { path: path.to_path_buf(), limit: MAX_FILE_BYTES };
            return Err(OpError::BadImport(too_large).into());
        }
        String::from_utf8(bytes).map_err(|_| {
            CliError::Op(OpError::BadImport(StoreError::Parse {
                path: path.to_path_buf(),
                yaml_path: ".".to_owned(),
                line: None,
                column: None,
                message: "the file is not UTF-8 text".to_owned(),
            }))
        })
    }

    /// Why the file at `path` can't be read, with the code `retirecraft-cli call import_history` gives for the same
    /// case: a path the roots refuse, or a hard link, is `path_refused` (§9.4); a folder or other non-file is the
    /// store's `NotRegular` as `not_a_file` gives it (`import_invalid` for an import); a missing file or another I/O
    /// failure is `store`. Each names the agent's path.
    fn unreadable(&self, path: &Path, refusal: Refusal, not_a_file: fn(StoreError) -> OpError) -> CliError {
        let path_buf = path.to_path_buf();
        match refusal {
            Refusal::Roots(_) | Refusal::HardLink { .. } => self.refused(path, Access::Read, &refusal),
            Refusal::NotAFile { .. } => not_a_file(StoreError::NotRegular { path: path_buf }).into(),
            Refusal::Io { source, .. } => OpError::Store(StoreError::Io { path: path_buf, source }).into(),
        }
    }

    /// A refusal that names the path, the access and the roots (§9.4).
    fn refused(&self, path: &Path, access: Access, refusal: &Refusal) -> CliError {
        let names_roots = matches!(refusal, Refusal::Roots(AccessError::Outside { .. }));
        let roots = if names_roots {
            String::new()
        } else {
            format!("; file access is confined to {}", self.confined.describe())
        };
        CliError::Refused(format!("{access} access to {} was refused: {refusal}{roots}", path.display()))
    }
}

/// A destructive operation (§9.4): a preview with a token, unless the call applies it with `confirm: true` or with the
/// token of a preview of exactly this change against what the session holds now.
fn destructive(session: &Session, op: &str, args: &Value) -> Result<Value, CliError> {
    let given = args.get(token::TOKEN_KEY).and_then(Value::as_str).map(str::to_owned);
    let args = without(args, token::TOKEN_KEY);
    let confirmed = args.get("confirm").and_then(Value::as_bool) == Some(true);
    if given.is_some() && confirmed {
        return Err(CliError::Usage(format!("give `confirm: true` or `{}`, not both", token::TOKEN_KEY)));
    }
    if confirmed {
        return Ok(retirecraft_ops::call(session, op, args)?);
    }
    let preview_args = token::without_confirm(&args);
    let mut preview = retirecraft_ops::call(session, op, args)?;
    let Some(given) = given else {
        if token::is_preview(&preview) {
            let issued = token::issue_in_session(session, op, &preview_args, &preview)?;
            token::announce(&mut preview, &issued, token::Surface::Mcp);
        }
        return Ok(preview);
    };
    if !token::is_preview(&preview) {
        return Err(CliError::NoPreview);
    }
    if token::issue_in_session(session, op, &preview_args, &preview)? != given {
        return Err(CliError::PreviewChanged);
    }
    let mut apply = preview_args;
    if let Value::Object(map) = &mut apply {
        map.insert("confirm".to_owned(), Value::Bool(true));
    }
    Ok(retirecraft_ops::call(session, op, apply)?)
}

/// `args` without `key`.
fn without(args: &Value, key: &str) -> Value {
    match args {
        Value::Object(map) => {
            Value::Object(map.iter().filter(|(k, _)| *k != key).map(|(k, v)| (k.clone(), v.clone())).collect())
        }
        other => other.clone(),
    }
}

/// The MCP tool for `op`: its name, a title, the description with what §9.4 adds, its schema (with `preview_token`
/// for a destructive one) and annotations.
fn definition(op: &retirecraft_ops::Op) -> Value {
    let name = op.name;
    let destructive = token::is_destructive(name);
    let read_only = READ_ONLY.contains(&name);
    // The server answers one call at a time and does not take MCP's cancellation, so a run can't be cancelled here
    // (AGENTS.md rule 15; docs/gaps.d/90-mcp-no-cancel.md).
    let mut description = op.description.replace("Can be cancelled.", NO_CANCEL_NOTE);
    let mut add = |text: &str| {
        if !description.contains(text) {
            description.push(' ');
            description.push_str(text);
        }
    };
    if PROJECTING.contains(&name) {
        add(ADVICE_GUARD);
    }
    if name == retirecraft_ops::import::IMPORT_HISTORY {
        add(IMPORT_NOTE);
    }
    if name == retirecraft_ops::figures::CHECK_FIGURES {
        add(CHECK_NOTE);
    }
    // Each fact once: the registry's text for a removal already says it is destructive and to ask the user.
    if destructive {
        add(if op.description.contains("Destructive") { TOKEN_NOTE } else { DESTRUCTIVE_NOTE });
    }
    // `save` writes; `set_figures`' own text already says it is kept until saved.
    let saves_later = !read_only && name != retirecraft_ops::history::SAVE && !WRITES_AT_ONCE.contains(&name);
    if saves_later && !op.description.to_lowercase().contains("until saved") {
        add(UNSAVED_NOTE);
    }
    let mut schema = (op.schema)();
    if name == retirecraft_ops::figures::CHECK_FIGURES
        && let Some(Value::Object(properties)) = schema.get_mut("properties")
    {
        properties.insert(
            "path".to_owned(),
            json!({
                "type": "string",
                "description": "A figures file to check, by its path inside the automation roots: read here and given to the operation as `file`. Give this or `file`, not both."
            }),
        );
    }
    if destructive && let Some(Value::Object(properties)) = schema.get_mut("properties") {
        properties.insert(
            token::TOKEN_KEY.to_owned(),
            json!({
                "type": "string",
                "description": "The token of a preview of this change: applies exactly that change. Refused if the change, or what it read, has changed since."
            }),
        );
    }
    let title = title(name);
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": schema,
        "annotations": {
            "title": title,
            "readOnlyHint": read_only,
            "destructiveHint": destructive || name == retirecraft_ops::history::SAVE,
            "idempotentHint": read_only,
            "openWorldHint": false,
        },
    })
}

/// `remove_person` as "Remove person"; `monte_carlo` as "Monte Carlo".
fn title(name: &str) -> String {
    if name == "monte_carlo" {
        return "Monte Carlo".to_owned();
    }
    let spaced = name.replace('_', " ");
    let mut chars = spaced.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// A tool result: the JSON as text, and as structured content when it is an object.
fn result(value: &Value) -> Value {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    let mut r = Map::new();
    r.insert("content".to_owned(), json!([{"type": "text", "text": text}]));
    if value.is_object() {
        r.insert("structuredContent".to_owned(), value.clone());
    }
    Value::Object(r)
}

/// A tool error: `code: message` as text, and `{error: {code, message}}` as structured content.
fn error_result(error: &CliError) -> Value {
    let code = error.code().unwrap_or("internal");
    let message = error.to_string();
    json!({
        "content": [{"type": "text", "text": format!("{code}: {message}")}],
        "structuredContent": {"error": {"code": code, "message": message}},
        "isError": true,
    })
}

impl Tools for RetireTools {
    fn instructions(&self) -> String {
        format!(
            "RetireCraft's MCP server: every operation of the app is a tool, and its results and errors are what \
             `retirecraft-cli call` gives. {ADVICE_GUARD} The server keeps one session while it runs: a change stays \
             in memory, `undo` and `redo` work across calls, and nothing is written to the data folder until the \
             `save` tool is called, except by the tools that say they write at once (creating, duplicating and \
             deleting a household, and restoring a snapshot); changes not saved are lost when the server stops. \
             Households are named by id, never by path. Destructive tools preview first and change nothing without \
             `confirm: true` or the preview's `preview_token`: ask the user before applying one. File access is \
             confined, and a write root can also be read: {}. A relative path is taken from the first write root. \
             Text is in English.",
            self.confined.describe()
        )
    }

    fn list(&mut self) -> Vec<Value> {
        self.tools.clone()
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        // The server refuses a call to a tool that is not listed, or with arguments its schema refuses, before here.
        match self.run(name, args) {
            Ok(value) => result(&value),
            Err(e) => error_result(&e),
        }
    }
}

/// The server over `confined` and the data folder `data_dir`.
pub fn server(confined: Confined, data_dir: Option<PathBuf>) -> Server<RetireTools> {
    let info =
        Info { name: "retirecraft", title: "RetireCraft", version: env!("CARGO_PKG_VERSION"), max_line: MAX_LINE };
    Server::new(info, RetireTools::new(confined, data_dir))
        .with_options(Options { strict_request_ids: true, ..Options::default() })
}

/// Serve `input` until it closes. Only protocol messages go to `output`; a note of changes left unsaved goes to `err`.
///
/// # Errors
/// Reading the client's messages or writing the replies failed.
pub fn serve(
    confined: Confined,
    data_dir: Option<PathBuf>,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), CliError> {
    let mut server = server(confined, data_dir);
    // The notice is written even when the client went away mid-stream, which ends `serve` with an error.
    let served = server.serve(input, output);
    if let Some(unsaved) = server.tools().unsaved() {
        // Best effort: stderr failing too must not hide why `serve` ended.
        let _ = writeln!(
            err,
            "warning: the server stopped with changes that were not saved ({}); they are lost",
            unsaved.join(", ")
        );
    }
    Ok(served?)
}
