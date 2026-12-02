//! The `retirecraft-cli` binary: wires the process to [`retirecraft_cli::run`] and nothing else.

use std::process::ExitCode;

fn main() -> ExitCode {
    // `args_os`, never `std::env::args`, which panics on a name that is not valid Unicode.
    ExitCode::from(retirecraft_cli::run(std::env::args_os(), &mut std::io::stdout(), &mut std::io::stderr()))
}
