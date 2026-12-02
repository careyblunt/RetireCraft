//! Writes shell completions (bash, zsh, fish, elvish, PowerShell) and a man page per command into
//! a folder, from the same clap command the CLI parses with (RFC-0018 §1.9):
//! `cargo run -p retirecraft-cli --example generate -- <dir>`.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use clap_complete::Shell;

fn generate(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut cmd = retirecraft_cli::command();
    for shell in [Shell::Bash, Shell::Zsh, Shell::Fish, Shell::Elvish, Shell::PowerShell] {
        clap_complete::generate_to(shell, &mut cmd, "retirecraft-cli", dir)?;
    }
    clap_mangen::generate_to(retirecraft_cli::command(), dir)
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let [dir] = args.as_slice() else {
        eprintln!("error: usage: generate <dir>");
        return ExitCode::from(2);
    };
    match generate(Path::new(dir)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
