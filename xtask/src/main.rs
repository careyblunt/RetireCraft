//! RetireCraft development tasks.
//!
//! `cargo xtask ci` runs every check a pull request must pass: rustfmt, clippy with
//! `-D warnings`, the tests and `cargo deny check`. Later M0 and M1 issues add the attribution
//! check, the i18n scan and the neutrality scan to it (docs/07 §14.1).
//!
//! Adapted from CashCraft's `xtask/src/main.rs` (MIT OR Apache-2.0, used under MIT; ATTRIBUTION.md).

use std::error::Error;
use std::path::Path;
use std::process::{Command, ExitCode};

use image::ExtendedColorType;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use retirecraft_icon::{APPLE_MARGIN, launcher_png, pack_icns, png_bytes, render, render_with_margin};

/// The bundle id (docs/07 §13.3), which names the Linux icon files. The identity file that will
/// hold it (`crates/update/src/identity.rs`) does not exist yet.
const BUNDLE_ID: &str = "com.bluntindustries.retirecraft";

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

/// Writes `assets/app-icon/`: the Linux `hicolor` PNGs, the Windows `.ico`, the macOS 1024 px
/// master and `.icns`, and the launcher catalog PNG.
fn icons() -> Result<(), Box<dyn Error>> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/app-icon");
    for size in [16, 24, 32, 48, 64, 128, 256, 512] {
        let dir = out.join(format!("hicolor/{size}x{size}/apps"));
        std::fs::create_dir_all(&dir)?;
        render(size).save(dir.join(format!("{BUNDLE_ID}.png")))?;
    }

    let mut frames = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
        let icon = render(size);
        frames.push(IcoFrame::as_png(icon.as_raw(), size, size, ExtendedColorType::Rgba8)?);
    }
    IcoEncoder::new(std::fs::File::create(out.join("retirecraft.ico"))?).encode_images(&frames)?;

    // Apple's grid leaves a transparent margin around the tile.
    render_with_margin(1024, APPLE_MARGIN).save(out.join("retirecraft-1024.png"))?;
    let mut slots = Vec::new();
    for (kind, size) in [
        (*b"icp4", 16),
        (*b"icp5", 32),
        (*b"icp6", 64),
        (*b"ic07", 128),
        (*b"ic08", 256),
        (*b"ic09", 512),
        (*b"ic10", 1024),
        (*b"ic11", 32),
        (*b"ic12", 64),
        (*b"ic13", 256),
        (*b"ic14", 512),
    ] {
        // The grid's margin only from 128 px up, where it still leaves room for the drawing.
        let icon = if size >= 128 { render_with_margin(size, APPLE_MARGIN) } else { render(size) };
        slots.push((kind, png_bytes(&icon)?));
    }
    std::fs::write(out.join("retirecraft.icns"), pack_icns(&slots)?)?;

    let launcher = launcher_png()?;
    let launcher_path = out.join("retirecraft-launcher.png");
    std::fs::write(&launcher_path, &launcher)?;
    let side = image::load_from_memory(&launcher)?.width();
    println!("icons: wrote {} ({side} px, {} bytes)", out.display(), launcher.len());
    Ok(())
}

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let ok = match task.as_str() {
        "ci" => ci(),
        "icons" => match icons() {
            Ok(()) => true,
            Err(e) => {
                eprintln!("error: icons: {e}");
                false
            }
        },
        _ => {
            eprintln!("usage: cargo xtask ci | icons");
            false
        }
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
