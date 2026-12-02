//! RetireCraft's command line and MCP server (docs/07 §9.3, §9.4; RFC-0018, RFC-0015).
//!
//! `main` only calls [`run`]; tests call it too. No operations exist yet: they arrive with
//! `retirecraft-ops`, so the only subcommand is `mcp`, and its tool list is empty.

use std::ffi::OsString;
use std::io::{BufRead, Write};

use clap::Parser;
use confine::RootError;
use craft::mcp::roots::Roots;

mod cli;
pub mod confine;
mod error;
pub mod mcp;

pub use cli::{Cli, Command, McpArgs, command};
pub use error::CliError;

/// Success.
pub const EXIT_OK: u8 = 0;
/// The command failed.
pub const EXIT_FAILED: u8 = 1;
/// A usage error: the arguments were refused before any work started.
pub const EXIT_USAGE: u8 = 2;

/// Run with `args` (the program name first), the process's stdin as the client, results on `out`
/// and diagnostics on `err`. Returns the exit code.
pub fn run<I, A>(args: I, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = A>,
    A: Into<OsString> + Clone,
{
    run_with_input(args, &mut std::io::stdin().lock(), out, err)
}

/// [`run`] with the client's messages read from `input`.
pub fn run_with_input<I, A>(args: I, input: &mut dyn BufRead, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = A>,
    A: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            // Help and version go to stdout with exit 0; every real error to stderr with exit 2.
            if e.use_stderr() {
                let _ = write!(err, "{}", e.render());
                return EXIT_USAGE;
            }
            let _ = write!(out, "{}", e.render());
            return EXIT_OK;
        }
    };
    match execute(cli.command, input, out) {
        Ok(()) => EXIT_OK,
        Err(e) => {
            let _ = writeln!(err, "error: {e}");
            EXIT_FAILED
        }
    }
}

fn execute(command: Command, input: &mut dyn BufRead, out: &mut dyn Write) -> Result<(), CliError> {
    match command {
        Command::Mcp(args) => {
            let roots =
                Roots::required(&args.automation_read_root, &args.automation_write_root).map_err(RootError::from)?;
            mcp::serve(confine::Confined::new(roots)?, input, out)
        }
    }
}
