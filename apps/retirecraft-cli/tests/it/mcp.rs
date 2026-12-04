//! docs/07 §9.4: the server refuses to start unconfined, serves every operation as a tool over one session, previews
//! destructive tools with a token, and confines the paths an agent gives.

use std::ffi::OsString;
use std::path::Path;

use craft::mcp::roots::{Roots, display_path};
use craft::mcp_server::Server;
use craft_testkit::mcp::McpChild;
use craft_testkit::temp::TempDir;
use retirecraft_cli::confine::Confined;
use retirecraft_cli::mcp::{ADVICE_GUARD, PROJECTING, RetireTools};
use serde_json::{Value, json};

use crate::support::{args, in_root, json_lines, request, run, sample_root};

fn roots() -> (TempDir, TempDir) {
    (TempDir::new("read").unwrap(), TempDir::new("write").unwrap())
}

fn with_roots(read: &TempDir, write: &TempDir) -> Vec<OsString> {
    let mut words = args(&["mcp", "--automation-read-root"]);
    words.push(read.path().into());
    words.push("--automation-write-root".into());
    words.push(write.path().into());
    words
}

fn initialize() -> String {
    [
        request(
            1,
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
        ),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n".to_owned(),
    ]
    .concat()
}

fn session() -> String {
    [initialize(), request(2, "tools/list", json!({}))].concat()
}

/// A client talking to the server in this process, one JSON-RPC line at a time, over the sample household's data
/// folder. The roots are a read root and a write root of their own.
struct Client {
    server: Server<RetireTools>,
    next: u32,
    data: tempfile::TempDir,
    read: TempDir,
    write: TempDir,
}

impl Client {
    fn new() -> Self {
        let (read, write) = roots();
        let data = sample_root();
        let roots = Roots::required(&[read.path().to_path_buf()], &[write.path().to_path_buf()]).unwrap();
        let mut server = retirecraft_cli::mcp::server(Confined::new(roots).unwrap(), Some(data.path().to_path_buf()));
        for line in initialize().lines() {
            server.handle_line(line);
        }
        Self { server, next: 10, data, read, write }
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let reply = self.server.handle_line(&request(self.next, method, params)).unwrap();
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert!(reply.get("error").is_none(), "{reply}");
        reply["result"].clone()
    }

    fn tools(&mut self) -> Vec<Value> {
        self.rpc("tools/list", json!({}))["tools"].as_array().unwrap().clone()
    }

    /// The tool's result as `Ok`, or its error's `(code, message)`.
    fn call(&mut self, name: &str, arguments: Value) -> Result<Value, (String, String)> {
        let result = self.rpc("tools/call", json!({"name": name, "arguments": arguments}));
        if result["isError"] == true {
            let error = &result["structuredContent"]["error"];
            return Err((error["code"].as_str().unwrap().to_owned(), error["message"].as_str().unwrap().to_owned()));
        }
        // The text and the structured content are the same JSON.
        let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, result["structuredContent"]);
        Ok(text)
    }

    fn ok(&mut self, name: &str, arguments: Value) -> Value {
        self.call(name, arguments).unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    fn scenario_ids(&mut self) -> Vec<String> {
        let listed = self.ok("list_scenarios", json!({"household": "flat-sample"}));
        listed["scenarios"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_owned()).collect()
    }

    fn clone_base(&mut self, id: &str) {
        self.ok("clone_scenario", json!({"household": "flat-sample", "from": "base", "id": id, "name": id}));
    }

    fn household_file(&self) -> Vec<u8> {
        std::fs::read(self.data.path().join("households").join("flat-sample.yaml")).unwrap()
    }
}

/// What `retirecraft-cli call` gives for the same operation and arguments: the JSON, or the error line.
fn cli_call(root: &Path, op: &str, arguments: &Value) -> Result<Value, String> {
    let outcome = run(&in_root(root, &["call", op, "--args", &arguments.to_string()]), b"");
    if outcome.code == 0 { Ok(serde_json::from_slice(&outcome.out).unwrap()) } else { Err(outcome.err) }
}

const HISTORY_CSV: &str =
    "year,stocks,bonds,inflation\n2000,0.05,0.03,0.02\n2001,-0.10,0.04,0.03\n2002,0.12,0.02,0.02\n";

#[test]
fn it_refuses_to_start_when_either_root_is_missing() {
    let (read, write) = roots();
    let mut read_only = args(&["mcp", "--automation-read-root"]);
    read_only.push(read.path().into());
    let mut write_only = args(&["mcp", "--automation-write-root"]);
    write_only.push(write.path().into());
    for words in [args(&["mcp"]), read_only, write_only] {
        // The client is already talking: nothing is answered, because the server never starts.
        let outcome = run(&words, session().as_bytes());
        assert_eq!(outcome.code, 2, "{}", outcome.err);
        assert!(outcome.out.is_empty());
        assert!(outcome.err.contains("--automation-"), "{}", outcome.err);
    }
}

#[test]
fn it_refuses_a_root_that_is_not_a_folder() {
    let (read, write) = roots();
    let file = write.path().join("file.txt");
    std::fs::write(&file, b"x").unwrap();
    for bad in [read.path().join("missing"), file] {
        let mut words = args(&["mcp", "--automation-read-root"]);
        words.push(bad.into());
        words.push("--automation-write-root".into());
        words.push(write.path().into());
        let outcome = run(&words, session().as_bytes());
        assert_eq!(outcome.code, 1);
        assert!(outcome.out.is_empty());
    }
}

#[test]
fn tools_list_names_every_operation() {
    let (read, write) = roots();
    let outcome = run(&with_roots(&read, &write), session().as_bytes());
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    let replies = json_lines(&outcome.out);
    assert!(outcome.err.is_empty(), "{}", outcome.err);
    assert_eq!(replies.len(), 2, "the notification gets no reply");
    assert_eq!(replies[0]["id"], 1);
    let instructions = replies[0]["result"]["instructions"].as_str().unwrap();
    for named in [display_path(read.path()), display_path(write.path())] {
        assert!(instructions.contains(&named.display().to_string()), "{instructions}");
    }
    assert!(instructions.contains(ADVICE_GUARD), "{instructions}");
    assert_eq!(replies[1]["id"], 2);
    let listed: Vec<&str> =
        replies[1]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    let operations: Vec<&str> = retirecraft_ops::OPERATIONS.iter().map(|op| op.name).collect();
    assert_eq!(listed, operations);
}

#[test]
fn descriptions_carry_the_advice_guard_and_say_to_ask_before_a_destructive_change() {
    let mut client = Client::new();
    for tool in client.tools() {
        let name = tool["name"].as_str().unwrap();
        let description = tool["description"].as_str().unwrap();
        assert!(!description.contains("  "), "{name}: {description}");
        if PROJECTING.contains(&name) {
            assert_eq!(description.matches(ADVICE_GUARD).count(), 1, "{name}: {description}");
        }
        if retirecraft_cli::token::is_destructive(name) {
            assert!(description.contains("ask the user"), "{name}: {description}");
            assert!(tool["inputSchema"]["properties"]["preview_token"].is_object(), "{name}");
            assert_eq!(tool["annotations"]["destructiveHint"], true, "{name}");
        }
    }
    let monte_carlo = client.tools().into_iter().find(|t| t["name"] == "monte_carlo").unwrap();
    assert_eq!(monte_carlo["title"], "Monte Carlo");
    let compare = client.tools().into_iter().find(|t| t["name"] == "compare").unwrap();
    assert!(!compare["description"].as_str().unwrap().to_lowercase().contains("best"));
}

#[test]
fn a_tool_call_gives_what_call_gives() {
    let mut client = Client::new();
    let root = client.data.path().to_path_buf();
    let listed = json!({"household": "flat-sample"});
    assert_eq!(client.ok("list_scenarios", listed.clone()), cli_call(&root, "list_scenarios", &listed).unwrap());

    // A failure has the same code and the same words.
    let bad = json!({"household": "flat-sample", "from": "nope", "id": "x", "name": "x"});
    let (code, message) = client.call("clone_scenario", bad.clone()).unwrap_err();
    let line = cli_call(&root, "clone_scenario", &bad).unwrap_err();
    assert_eq!(line.trim_end(), format!("error: {code}: {message}"));
    assert_eq!(code, "scenario_not_found");
}

#[test]
fn undo_and_redo_work_across_calls_and_nothing_is_written_until_save() {
    let mut client = Client::new();
    let before = client.household_file();
    client.clone_base("alt");
    assert!(client.scenario_ids().contains(&"alt".to_owned()));
    assert_eq!(client.household_file(), before, "a change waits for `save`");

    client.ok("undo", json!({}));
    assert!(!client.scenario_ids().contains(&"alt".to_owned()));
    client.ok("redo", json!({}));
    assert!(client.scenario_ids().contains(&"alt".to_owned()));

    client.ok("save", json!({}));
    assert_ne!(client.household_file(), before);
}

#[test]
fn the_server_says_on_stderr_when_it_stops_with_changes_not_saved() {
    let (read, write) = roots();
    let data = sample_root();
    let mut words = with_roots(&read, &write);
    words.extend(["--data-dir".into(), data.path().into()]);
    let clone = json!({"name": "clone_scenario", "arguments": {"household": "flat-sample", "from": "base", "id": "alt", "name": "alt"}});
    let input = [initialize(), request(2, "tools/call", clone)].concat();
    let outcome = run(&words, input.as_bytes());
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(outcome.err.contains("not saved") && outcome.err.contains("flat-sample"), "{}", outcome.err);
}

#[test]
fn the_unsaved_notice_names_the_figures_only_while_session_status_has_them_unsaved() {
    let mut client = Client::new();
    let unsaved = |client: &mut Client| client.server.tools().unsaved();
    client.clone_base("alt");
    client.ok("set_figures", json!({"pack": "flat", "tax_year": 2026, "figures": {"zero_rate_band": 12000.0}}));
    assert_eq!(unsaved(&mut client), Some(vec!["flat-sample".to_owned(), "figures".to_owned()]));
    // Undone back to the figures on disk: only the household is left unsaved.
    client.ok("undo", json!({}));
    assert_eq!(unsaved(&mut client), Some(vec!["flat-sample".to_owned()]));
    client.ok("save", json!({}));
    assert_eq!(unsaved(&mut client), None);
}

#[test]
fn two_previews_of_an_unchanged_session_give_the_same_token() {
    let mut client = Client::new();
    // Once with the household as the file holds it, once as the session holds it with an unsaved change.
    client.clone_base("alt");
    client.ok("save", json!({}));
    let delete = json!({"household": "flat-sample", "id": "alt"});
    let token = |client: &mut Client| client.ok("delete_scenario", delete.clone())["preview_token"].clone();
    assert_eq!(token(&mut client), token(&mut client));
    client.clone_base("other");
    assert_eq!(token(&mut client), token(&mut client));
}

#[test]
fn a_destructive_tool_without_confirm_previews_and_changes_nothing() {
    let mut client = Client::new();
    client.clone_base("alt");
    client.ok("save", json!({}));
    let before = client.household_file();

    let preview = client.ok("delete_scenario", json!({"household": "flat-sample", "id": "alt"}));
    assert_eq!(preview["preview"], true);
    assert!(preview["preview_token"].as_str().is_some_and(|t| !t.is_empty()));
    assert!(preview["next"].as_str().unwrap().contains("preview_token"));
    client.ok("save", json!({}));
    assert_eq!(client.household_file(), before);
    assert!(client.scenario_ids().contains(&"alt".to_owned()));
}

#[test]
fn a_preview_token_applies_the_change_and_a_stale_one_is_refused() {
    let mut client = Client::new();
    client.clone_base("alt");
    let delete = json!({"household": "flat-sample", "id": "alt"});
    let token = client.ok("delete_scenario", delete.clone())["preview_token"].as_str().unwrap().to_owned();

    // Another change, not saved: the preview of deleting `alt` reads the same, the household does not.
    client.ok("rename_scenario", json!({"household": "flat-sample", "id": "base", "name": "Renamed"}));
    let mut stale = delete.clone();
    stale["preview_token"] = json!(token);
    let (code, _) = client.call("delete_scenario", stale).unwrap_err();
    assert_eq!(code, "preview_token_stale");
    assert!(client.scenario_ids().contains(&"alt".to_owned()));

    let token = client.ok("delete_scenario", delete.clone())["preview_token"].as_str().unwrap().to_owned();
    let mut fresh = delete;
    fresh["preview_token"] = json!(token);
    let applied = client.ok("delete_scenario", fresh);
    assert!(applied.get("preview").is_none(), "{applied}");
    assert!(!client.scenario_ids().contains(&"alt".to_owned()));
}

#[test]
fn confirm_applies_a_destructive_tool_and_undo_restores_it() {
    let mut client = Client::new();
    client.clone_base("alt");
    client.ok("delete_scenario", json!({"household": "flat-sample", "id": "alt", "confirm": true}));
    assert!(!client.scenario_ids().contains(&"alt".to_owned()));
    client.ok("undo", json!({}));
    assert!(client.scenario_ids().contains(&"alt".to_owned()));
}

#[test]
fn households_are_reached_by_id_and_a_path_is_refused_as_an_id() {
    let mut client = Client::new();
    let listed = client.ok("list_households", json!({}));
    assert!(listed["households"].as_array().unwrap().iter().any(|h| h["id"] == "flat-sample"));
    let outside = client.write.path().join("flat-sample");
    let outside = outside.to_string_lossy().into_owned();
    for id in ["../households/flat-sample", r"..\flat-sample", "C:/flat-sample", "/flat-sample", outside.as_str()] {
        for (tool, args) in [
            ("get_household", json!({"household": id})),
            ("list_snapshots", json!({"household": id})),
            ("delete_household", json!({"household": id, "confirm": true})),
            ("duplicate_household", json!({"household": "flat-sample", "name": "Copy", "id": id})),
            ("duplicate_household", json!({"household": id, "name": "Copy"})),
        ] {
            let (code, _) = client.call(tool, args).unwrap_err();
            assert_eq!(code, "bad_household_id", "{tool} with {id:?}");
        }
    }
    assert!(client.household_file().starts_with(b"#"), "the household is where it was");
    assert_eq!(std::fs::read_dir(client.write.path()).unwrap().count(), 0, "nothing was written outside");
}

#[test]
fn a_household_file_that_does_not_read_can_be_deleted_with_its_preview_token() {
    let mut client = Client::new();
    let file = client.data.path().join("households").join("flat-sample.yaml");
    std::fs::write(&file, [0xffu8, 0xfe, 0x00]).unwrap();
    let preview = client.ok("delete_household", json!({"household": "flat-sample"}));
    assert!(preview["current_unreadable"].is_object(), "{preview}");
    let token = preview["preview_token"].as_str().unwrap().to_owned();
    client.ok("delete_household", json!({"household": "flat-sample", "preview_token": token}));
    assert!(!file.exists());
}

#[test]
fn an_import_path_is_read_inside_the_roots_and_refused_outside_them() {
    let mut client = Client::new();
    let outside = TempDir::new("outside").unwrap();
    let secret = outside.path().join("returns.csv");
    std::fs::write(&secret, HISTORY_CSV).unwrap();
    let (code, message) = client.call("import_history", json!({"path": secret.to_str().unwrap()})).unwrap_err();
    assert_eq!(code, "path_refused");
    for named in
        [secret.display().to_string(), "read".to_owned(), display_path(client.read.path()).display().to_string()]
    {
        assert!(message.contains(&named), "{named} missing from: {message}");
    }

    // The same file inside a read root, by absolute path, and inside the write root, by relative path.
    std::fs::write(client.read.path().join("returns.csv"), HISTORY_CSV).unwrap();
    std::fs::write(client.write.path().join("returns.csv"), HISTORY_CSV).unwrap();
    let inside = client.read.path().join("returns.csv");
    let read = client.ok("import_history", json!({"path": inside.to_str().unwrap()}));
    let relative = client.ok("import_history", json!({"path": "returns.csv"}));
    let pasted = client.ok("import_history", json!({"csv": HISTORY_CSV, "source": "returns.csv"}));
    assert_eq!(read, pasted);
    assert_eq!(relative, pasted);
}

#[test]
fn an_import_refusal_names_the_file_it_read() {
    let mut client = Client::new();
    std::fs::write(client.write.path().join("broken.csv"), "year,stocks\n2000,x\n").unwrap();
    let (code, message) = client.call("import_history", json!({"path": "broken.csv"})).unwrap_err();
    assert_eq!(code, "import_invalid");
    assert!(message.contains("broken.csv"), "{message}");
}

#[test]
fn an_import_of_a_missing_file_or_a_folder_gives_what_call_gives() {
    let mut client = Client::new();
    std::fs::create_dir(client.read.path().join("folder.csv")).unwrap();
    let root = client.data.path().to_path_buf();
    for name in ["missing.csv", "folder.csv"] {
        let path = client.read.path().join(name);
        let arguments = json!({"path": path.to_str().unwrap()});
        let (code, message) = client.call("import_history", arguments.clone()).unwrap_err();
        let line = cli_call(&root, "import_history", &arguments).unwrap_err();
        assert!(line.starts_with(&format!("error: {code}: ")), "{name}: MCP {code}, CLI {line}");
        assert_ne!(code, "path_refused", "{name}");
        assert!(message.contains(name), "{name}: {message}");
    }
}

/// Takes `replies` reply lines, then fails as a pipe whose reader has gone.
struct ClosesAfter {
    replies: usize,
}

impl std::io::Write for ClosesAfter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.replies == 0 {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.replies -= buf.iter().filter(|b| **b == b'\n').count().min(self.replies);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_unsaved_notice_is_written_when_the_client_goes_away() {
    let (read, write) = roots();
    let data = sample_root();
    let roots = Roots::required(&[read.path().to_path_buf()], &[write.path().to_path_buf()]).unwrap();
    let clone = json!({"name": "clone_scenario", "arguments": {"household": "flat-sample", "from": "base", "id": "alt", "name": "alt"}});
    let figures = json!({"name": "set_figures", "arguments": {"pack": "flat", "tax_year": 2026, "figures": {"zero_rate_band": 12000.0}}});
    let input = [
        initialize(),
        request(2, "tools/call", clone),
        request(3, "tools/call", figures),
        request(4, "tools/list", json!({})),
    ]
    .concat();
    let (mut out, mut err) = (ClosesAfter { replies: 3 }, Vec::new());
    let served = retirecraft_cli::mcp::serve(
        Confined::new(roots).unwrap(),
        Some(data.path().to_path_buf()),
        &mut std::io::Cursor::new(input.into_bytes()),
        &mut out,
        &mut err,
    );
    assert!(served.is_err(), "the pipe closed before the last reply");
    let err = String::from_utf8(err).unwrap();
    // A household and the figures are both unsaved, and both are named.
    assert!(err.contains("not saved") && err.contains("flat-sample") && err.contains("figures"), "{err}");
}

#[test]
fn it_refuses_a_call_to_a_tool_that_does_not_exist() {
    let (read, write) = roots();
    let input = request(1, "tools/call", json!({"name": "no_such_tool", "arguments": {}}));
    let outcome = run(&with_roots(&read, &write), input.as_bytes());
    assert_eq!(outcome.code, 0);
    let replies = json_lines(&outcome.out);
    assert!(replies[0].get("error").is_some() || replies[0]["result"]["isError"] == true, "{:?}", replies[0]);
}

#[test]
fn the_built_binary_serves_over_real_pipes_and_refuses_without_roots() {
    let bin = env!("CARGO_BIN_EXE_retirecraft-cli");
    let (read, write) = roots();
    let no_env: [(&str, &str); 0] = [];
    let mut child = McpChild::spawn(bin, with_roots(&read, &write).into_iter().skip(1), no_env).unwrap();
    child.initialize("2025-06-18").unwrap();
    assert_eq!(child.list_tools().unwrap().len(), retirecraft_ops::OPERATIONS.len());
    let closed = child.close().unwrap();
    assert!(closed.status.is_some_and(|s| s.success()), "{closed:?}");

    let refused = std::process::Command::new(bin).arg("mcp").output().unwrap();
    assert_eq!(refused.status.code(), Some(2));
    assert!(refused.stdout.is_empty());
    assert!(!refused.stderr.is_empty());
}

const FIGURES_FILE: &str = "schema_version: 1\nyears:\n  '2026':\n    revision: 1\n    zero_rate_band: 5000.0\n";

#[test]
fn a_figures_file_to_check_is_read_inside_the_roots_and_refused_outside_them() {
    let mut client = Client::new();
    let outside = TempDir::new("outside").unwrap();
    let secret = outside.path().join("flat-2026.yaml");
    std::fs::write(&secret, FIGURES_FILE).unwrap();
    // Outside by absolute path, and by `..` out of each root.
    let escapes = [
        secret.clone(),
        client.read.path().join("..").join(outside.path().file_name().unwrap()).join("flat-2026.yaml"),
        Path::new("..").join(outside.path().file_name().unwrap()).join("flat-2026.yaml"),
    ];
    for path in escapes {
        let (code, _) = client.call("check_figures", json!({"path": path.to_str().unwrap()})).unwrap_err();
        assert_eq!(code, "path_refused", "{}", path.display());
    }

    // Inside a read root by absolute path, and inside the write root by relative path: what `file` gives.
    std::fs::write(client.read.path().join("flat-2026.yaml"), FIGURES_FILE).unwrap();
    std::fs::write(client.write.path().join("flat-2026.yaml"), FIGURES_FILE).unwrap();
    let inside = client.read.path().join("flat-2026.yaml");
    let read = client.ok("check_figures", json!({"path": inside.to_str().unwrap()}));
    let relative = client.ok("check_figures", json!({"path": "flat-2026.yaml"}));
    let given = client.ok("check_figures", json!({"file": {"name": "flat-2026.yaml", "text": FIGURES_FILE}}));
    assert_eq!(read, given);
    assert_eq!(relative, given);
    assert!(!given["years"].as_array().unwrap().is_empty(), "{given}");
    let (code, _) = client
        .call("check_figures", json!({"path": "flat-2026.yaml", "file": {"name": "x.yaml", "text": ""}}))
        .unwrap_err();
    assert_eq!(code, "bad_arguments");
}
