//! RetireCraft desktop app.
// No console window behind the app on Windows (release builds).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use retirecraft::i18n::trf;
use retirecraft::launch;
use std::process::ExitCode;
// The desktop window hands its accessibility tree to the platform only if eframe's `accesskit` feature is on, which builds
// this adapter (#319). Without it this line fails to compile. Not on Linux yet: see `Cargo.toml`.
#[cfg(any(windows, target_os = "macos"))]
use egui_winit::accesskit_winit as _;

fn main() -> ExitCode {
    let launch = match launch::parse(std::env::args().skip(1), |name| std::env::var(name).ok()) {
        Ok(launch) => launch,
        Err(error) => {
            eprintln!("{}", trf("error: {message}", &[("message", &error.message())]));
            return ExitCode::FAILURE;
        }
    };
    match retirecraft::app::run(launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{}", trf("error: {message}", &[("message", &message)]));
            ExitCode::FAILURE
        }
    }
}
