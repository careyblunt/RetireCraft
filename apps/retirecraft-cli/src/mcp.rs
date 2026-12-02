//! The MCP server: stdio JSON-RPC through `craft-mcp-server`, confined by `craft-mcp`'s roots.
//!
//! No operations exist yet (they arrive with `retirecraft-ops`), so the tool list is empty and the
//! instructions say so (AGENTS.md rule 15). The server starts no child process (RFC-0015 §3).

use std::io::{BufRead, Write};

use craft::mcp_server::{Info, Options, Server, Tools, text_result};
use serde_json::Value;

use crate::confine::Confined;
use crate::error::CliError;

/// The longest request line the server reads, in bytes.
const MAX_LINE: usize = 1 << 20;

/// The tools RetireCraft serves: none yet.
#[derive(Debug)]
pub struct RetireTools {
    confined: Confined,
}

impl RetireTools {
    pub fn new(confined: Confined) -> Self {
        Self { confined }
    }

    /// The confinement every file an operation touches goes through.
    pub fn confined(&self) -> &Confined {
        &self.confined
    }
}

impl Tools for RetireTools {
    fn instructions(&self) -> String {
        format!(
            "RetireCraft's MCP server has no tools yet: tools/list is empty, because the \
             operations are not built. Do not expect any result from this server. File access is \
             confined, and a write root can also be read: {}. A relative path is taken from the first \
             write root.",
            self.confined.describe()
        )
    }

    fn list(&mut self) -> Vec<Value> {
        Vec::new()
    }

    fn call(&mut self, name: &str, _args: &Value) -> Value {
        // The server refuses a call to a tool that is not listed before it gets here.
        text_result(format!("`{name}` is not available: this server has no tools yet"), true)
    }
}

/// The server over `confined`.
pub fn server(confined: Confined) -> Server<RetireTools> {
    let info =
        Info { name: "retirecraft", title: "RetireCraft", version: env!("CARGO_PKG_VERSION"), max_line: MAX_LINE };
    Server::new(info, RetireTools::new(confined))
        .with_options(Options { strict_request_ids: true, ..Options::default() })
}

/// Serve `input` until it closes. Only protocol messages go to `output`.
pub fn serve(confined: Confined, input: &mut dyn BufRead, output: &mut dyn Write) -> Result<(), CliError> {
    server(confined).serve(input, output)?;
    Ok(())
}
