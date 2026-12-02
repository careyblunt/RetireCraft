//! RetireCraft development tasks.
//!
//! `cargo xtask ci` runs every check a pull request must pass: rustfmt, clippy with
//! `-D warnings`, the tests and `cargo deny check`. Later M0 and M1 issues add the attribution
//! check, the i18n scan and the neutrality scan to it (docs/07 §14.1).
//!
//! Adapted from CashCraft's `xtask/src/main.rs` (MIT OR Apache-2.0, used under MIT; ATTRIBUTION.md).

use std::process::{Command, ExitCode};

/// One step of `ci`: a cargo subcommand and its arguments.
struct Step {
    name: &'static str,
    args: &'static [&'static str],
}

const CI: &[Step] = &[
    Step { name: "rustfmt", args: &["fmt", "--all", "--check"] },
    Step { name: "clippy", args: &["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"] },
    Step { name: "tests", args: &["test", "--workspace", "--locked"] },
    Step { name: "licences and sources", args: &["deny", "--locked", "check"] },
];

/// Runs one step and says how it ended. A step that could not start is a failure, never a pass.
fn run(step: &Step) -> bool {
    println!("$ cargo {}", step.args.join(" "));
    match Command::new(env!("CARGO")).args(step.args).status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("error: {} failed ({status})", step.name);
            false
        }
        Err(e) => {
            eprintln!("error: {} could not start: {e}", step.name);
            false
        }
    }
}

/// Runs every step, even after a failure, so one run reports every broken check.
fn ci() -> bool {
    let failed: Vec<&str> = CI.iter().filter(|step| !run(step)).map(|step| step.name).collect();
    if failed.is_empty() {
        println!("ci: all {} checks passed", CI.len());
        true
    } else {
        eprintln!("ci: failed: {}", failed.join(", "));
        if failed.contains(&"licences and sources") {
            eprintln!("ci: `cargo deny` needs cargo-deny: cargo install --locked cargo-deny");
        }
        false
    }
}

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let ok = match task.as_str() {
        "ci" => ci(),
        _ => {
            eprintln!("usage: cargo xtask ci");
            false
        }
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
