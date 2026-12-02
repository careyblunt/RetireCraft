//! RetireCraft's command line and MCP server (docs/07 §9.3, §9.4; RFC-0018, RFC-0015).
//!
//! `main` only calls [`run`]; tests call it too. `project` runs the operation of that name through
//! `retirecraft-ops`, as the desktop app does (P7). The MCP server's tool list is still empty.

use std::ffi::OsString;
use std::io::{BufRead, Write};

use clap::Parser;
use confine::RootError;
use craft::mcp::roots::Roots;

mod cli;
pub mod confine;
mod error;
pub mod mcp;
mod table;

pub use cli::{Cli, Command, McpArgs, ProjectArgs, command};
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
        // The reader closed early, as `| head` does: what it read was written, and there is nobody to tell.
        Err(CliError::Io(e)) if e.kind() == std::io::ErrorKind::BrokenPipe => EXIT_OK,
        Err(e) => {
            let _ = writeln!(err, "error: {e}");
            exit_code(&e)
        }
    }
}

/// A request refused before any work, such as a household id that is a path, is a usage error (exit 2); any other
/// failure exits 1.
fn exit_code(e: &CliError) -> u8 {
    match e {
        CliError::Op(op) if matches!(op.code(), "bad_household_id" | "bad_arguments") => EXIT_USAGE,
        _ => EXIT_FAILED,
    }
}

fn execute(command: Command, input: &mut dyn BufRead, out: &mut dyn Write) -> Result<(), CliError> {
    match command {
        Command::Project(args) => project(args, out),
        Command::Mcp(args) => {
            let roots =
                Roots::required(&args.automation_read_root, &args.automation_write_root).map_err(RootError::from)?;
            mcp::serve(confine::Confined::new(roots)?, input, out)
        }
    }
}

/// `project`: the operation through the registry, as the desktop app calls it, printed as a table or as JSON only.
fn project(args: ProjectArgs, out: &mut dyn Write) -> Result<(), CliError> {
    let mut session = retirecraft_ops::Session::open(args.data_dir.as_deref())?;
    let real = if args.real {
        Some(true)
    } else if args.nominal {
        Some(false)
    } else {
        None
    };
    let method = if args.deterministic { "deterministic" } else { "monte_carlo" };
    let request = serde_json::json!({
        "household": args.household,
        "scenario": args.scenario,
        "real": real,
        "method": method,
        "paths": args.paths,
        "seed": args.seed,
    });
    let result = retirecraft_ops::call(&mut session, retirecraft_ops::project::NAME, request)?;
    if args.json {
        serde_json::to_writer_pretty(&mut *out, &result).map_err(std::io::Error::from)?;
        writeln!(out)?;
    } else {
        let output: retirecraft_ops::project::Output = serde_json::from_value(result).map_err(|e| {
            retirecraft_ops::OpError::Internal(format!("the result could not be read back for the table: {e}"))
        })?;
        table::write(&output, out)?;
    }
    Ok(())
}
