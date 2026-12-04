//! A hostile-input sweep over MCP messages (docs/07 §14.5): damaged and adversarial input never
//! panics, never hangs, gets only JSON on stdout, and gets the reply it should.

use std::io::Cursor;
use std::sync::Arc;

use craft::mcp::roots::Roots;
use craft_testkit::hostile::{HammerConfig, hammer};
use craft_testkit::temp::TempDir;
use retirecraft_cli::confine::Confined;
use serde_json::{Value, json};

use crate::support::request;

fn serve(dir: &std::path::Path, input: &[u8]) -> Vec<u8> {
    let roots = Roots::required(&[dir.to_path_buf()], &[dir.to_path_buf()]).unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let confined = Confined::new(roots).unwrap();
    let data = Some(dir.join("data"));
    retirecraft_cli::mcp::serve(confined, data, &mut Cursor::new(input.to_vec()), &mut out, &mut err).unwrap();
    out
}

/// Every line out is one JSON-RPC reply or a batch of them.
fn assert_only_json_rpc(out: &[u8]) {
    for line in String::from_utf8_lossy(out).lines() {
        let value: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("not JSON ({e}): {line}"));
        let replies = value.as_array().cloned().unwrap_or_else(|| vec![value]);
        for reply in replies {
            assert_eq!(reply["jsonrpc"], "2.0", "{line}");
            assert!(reply.get("result").is_some() || reply.get("error").is_some(), "{line}");
        }
    }
}

fn seed() -> String {
    [
        request(1, "initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n".to_owned(),
        request(2, "tools/list", json!({})),
        request(3, "tools/call", json!({"name": "project", "arguments": {"path": "../../etc/passwd"}})),
        request(4, "resources/read", json!({"uri": "file:///etc/passwd"})),
        request(
            7,
            "tools/call",
            json!({"name": "check_figures", "arguments": {"file": {"name": "flat-2026.yaml", "text": "schema_version: 1\nyears:\n  '2026':\n    revision: 1\n    zero_rate_band: 5000.0\n"}}}),
        ),
        request(8, "tools/call", json!({"name": "check_figures", "arguments": {"pack": "flat", "path": "../flat-2026.yaml"}})),
        "[{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"ping\"},{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"prompts/list\"}]\n".to_owned(),
    ]
    .concat()
}

#[test]
fn damaged_messages_never_panic_and_only_json_comes_back() {
    let dir = Arc::new(TempDir::new("sweep").unwrap());
    let shared = Arc::clone(&dir);
    hammer(&HammerConfig::new("mcp messages", 1500), seed().as_bytes(), move |bytes| {
        let out = serve(shared.path(), bytes);
        assert_only_json_rpc(&out);
    });
}

/// What a hostile message must get back.
enum Reply {
    /// Exactly one reply, and it is a JSON-RPC error.
    Error,
    /// Exactly one reply, and it is a result.
    Result,
    /// A line with no request in it: no reply at all.
    Nothing,
}

#[test]
fn adversarial_messages_get_the_reply_they_should() {
    let dir = TempDir::new("adversarial").unwrap();
    let deep = format!("{}{}\n", "[".repeat(100_000), "]".repeat(100_000));
    let huge = format!("{}\n", "x".repeat(3 << 20));
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let batch = |n: usize| format!("[{}]\n", vec![ping; n].join(","));
    let call =
        |params: &str| format!("{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{params}}}\n");
    let line = |text: &str| format!("{text}\n").into_bytes();
    let cases: Vec<(&str, Vec<u8>, Reply)> = vec![
        ("deep nesting", deep.into_bytes(), Reply::Error),
        ("line over the limit", huge.into_bytes(), Reply::Error),
        ("batch over the limit", batch(1001).into_bytes(), Reply::Error),
        ("not UTF-8", b"\xff\xfe\x00 not utf-8\n".to_vec(), Reply::Error),
        ("blank lines", b"\n\n\n   \n".to_vec(), Reply::Nothing),
        ("null", line("null"), Reply::Error),
        ("empty object", line("{}"), Reply::Error),
        ("empty batch", line("[]"), Reply::Error),
        ("object id", line(r#"{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}"#), Reply::Error),
        ("out of range id", line(r#"{"jsonrpc":"2.0","id":1.5e999,"method":"ping"}"#), Reply::Error),
        ("numeric method", line(r#"{"jsonrpc":"2.0","id":1,"method":42}"#), Reply::Error),
        ("wrong jsonrpc", line(r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#), Reply::Error),
        ("unknown method", line(r#"{"jsonrpc":"2.0","id":1,"method":"no/such"}"#), Reply::Error),
        ("tool name an object", call(r#"{"name":{"x":1}}"#).into_bytes(), Reply::Error),
        ("tool that does not exist", call(r#"{"name":"..\\..\\x","arguments":[1]}"#).into_bytes(), Reply::Error),
        ("path-like tool name", call(r#"{"name":"../../etc/passwd"}"#).into_bytes(), Reply::Error),
        ("valid ping", line(ping), Reply::Result),
        ("valid batch", batch(3).into_bytes(), Reply::Result),
    ];
    for (label, input, expected) in &cases {
        let out = serve(dir.path(), input);
        let text = String::from_utf8_lossy(&out);
        let lines: Vec<&str> = text.lines().collect();
        if matches!(expected, Reply::Nothing) {
            assert!(lines.is_empty(), "{label}: {text}");
            continue;
        }
        assert_eq!(lines.len(), 1, "{label}: one reply expected, got {text}");
        let reply: Value = serde_json::from_str(lines[0]).unwrap();
        let replies = reply.as_array().cloned().unwrap_or_else(|| vec![reply]);
        assert!(!replies.is_empty(), "{label}");
        for r in replies {
            assert_eq!(r["jsonrpc"], "2.0", "{label}");
            match expected {
                Reply::Error => assert!(r.get("error").is_some() && r.get("result").is_none(), "{label}: {r}"),
                Reply::Result => assert!(r.get("result").is_some() && r.get("error").is_none(), "{label}: {r}"),
                Reply::Nothing => {}
            }
        }
    }
}

#[test]
fn a_valid_request_after_hostile_ones_is_still_answered() {
    let dir = TempDir::new("after").unwrap();
    let mut input = b"\xff\xff\n{\"broken\n[[[[\n".to_vec();
    input.extend_from_slice(request(7, "tools/list", json!({})).as_bytes());
    let out = serve(dir.path(), &input);
    let answered =
        String::from_utf8_lossy(&out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).any(|v| {
            v["id"] == 7
                && v["result"]["tools"].as_array().is_some_and(|t| t.len() == retirecraft_ops::OPERATIONS.len())
        });
    assert!(answered, "{}", String::from_utf8_lossy(&out));
}
