//! RetireCraft desktop app.
// No console window behind the app on Windows (release builds).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use retirecraft::launch;
use std::process::ExitCode;

fn main() -> ExitCode {
    let launch = match launch::parse(std::env::args().skip(1), |name| std::env::var(name).ok()) {
        Ok(launch) => launch,
        Err(error) => {
            eprintln!("{}", error.message());
            return ExitCode::FAILURE;
        }
    };
    match retirecraft::app::run(launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
