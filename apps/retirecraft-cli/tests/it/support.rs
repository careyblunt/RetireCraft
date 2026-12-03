//! What the integration tests share.

use std::ffi::OsString;
use std::io::Cursor;

/// The outcome of one `run`.
pub struct Outcome {
    pub code: u8,
    pub out: Vec<u8>,
    pub err: String,
}

/// Run the CLI through `run_with_input`, as `main` does, with `input` as the client's messages.
pub fn run(args: &[OsString], input: &[u8]) -> Outcome {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code =
        retirecraft_cli::run_with_input(args.iter().cloned(), &mut Cursor::new(input.to_vec()), &mut out, &mut err);
    Outcome { code, out, err: String::from_utf8_lossy(&err).into_owned() }
}

/// `retirecraft-cli <args>` from string arguments.
pub fn args(rest: &[&str]) -> Vec<OsString> {
    std::iter::once("retirecraft-cli").chain(rest.iter().copied()).map(OsString::from).collect()
}

/// The lines a server wrote, each parsed as JSON. Fails when a line is not JSON.
pub fn json_lines(out: &[u8]) -> Vec<serde_json::Value> {
    String::from_utf8_lossy(out)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("stdout line is not JSON ({e}): {line}")))
        .collect()
}

/// One request line.
pub fn request(id: u32, method: &str, params: serde_json::Value) -> String {
    format!("{}\n", serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
}

/// A data folder holding the flat pack's sample household, `flat-sample`, whose one scenario is `base`.
pub fn sample_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let households = root.path().join("households");
    std::fs::create_dir_all(&households).unwrap();
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/households/flat-sample.yaml");
    std::fs::copy(sample, households.join("flat-sample.yaml")).unwrap();
    root
}

/// `retirecraft-cli <rest> --data-dir <root>`.
pub fn in_root(root: &std::path::Path, rest: &[&str]) -> Vec<OsString> {
    let mut words = args(rest);
    words.push("--data-dir".into());
    words.push(root.into());
    words
}
