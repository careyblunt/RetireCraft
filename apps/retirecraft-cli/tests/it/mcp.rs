//! docs/07 §9.4: the server refuses to start unconfined, and answers the protocol with no tools.

use std::ffi::OsString;

use craft_testkit::mcp::McpChild;
use craft_testkit::temp::TempDir;
use serde_json::{Value, json};

use crate::support::{args, json_lines, request, run};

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

fn session() -> String {
    [
        request(
            1,
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
        ),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n".to_owned(),
        request(2, "tools/list", json!({})),
    ]
    .concat()
}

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
        assert_eq!(outcome.code, 1, "{}", outcome.err);
        assert!(outcome.out.is_empty());
        assert!(outcome.err.starts_with("error: "), "{}", outcome.err);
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
fn it_answers_initialize_and_an_empty_tool_list_and_says_so() {
    let (read, write) = roots();
    let outcome = run(&with_roots(&read, &write), session().as_bytes());
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(outcome.err.is_empty());
    let replies = json_lines(&outcome.out);
    assert_eq!(replies.len(), 2, "the notification gets no reply");
    assert_eq!(replies[0]["id"], 1);
    let instructions = replies[0]["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("no tools"), "{instructions}");
    assert_eq!(replies[1]["id"], 2);
    assert_eq!(replies[1]["result"]["tools"], Value::Array(Vec::new()));
}

#[test]
fn it_refuses_a_call_to_a_tool_that_does_not_exist() {
    let (read, write) = roots();
    let input = request(1, "tools/call", json!({"name": "project", "arguments": {}}));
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
    assert!(child.list_tools().unwrap().is_empty());
    let closed = child.close().unwrap();
    assert!(closed.status.is_some_and(|s| s.success()), "{closed:?}");

    let refused = std::process::Command::new(bin).arg("mcp").output().unwrap();
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).starts_with("error: "));
}
