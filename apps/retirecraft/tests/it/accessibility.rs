//! The desktop build hands the accessibility tree to the operating system (#319, docs/07 C9).
//!
//! egui builds an AccessKit tree every frame, but only eframe's `accesskit` feature builds the platform adapter
//! (`accesskit_winit`) that gives it to a screen reader. craft-ui-shell leaves the feature off, and this app's manifest
//! turns it on. Without it the window builds and runs, and every other test passes, yet a screen reader finds nothing
//! in it. Cargo writes an optional dependency into `Cargo.lock` only while some crate turns it on, so this reads the
//! lock. The lock covers every target; `src/main.rs` also fails to compile on Windows and macOS without the adapter.

#[test]
fn the_window_builds_the_platform_accessibility_adapter() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock");
    let lock = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("reading {path}: {error}"));
    // Each `[[package]]` entry of the lock, as its trimmed lines.
    let packages: Vec<Vec<&str>> =
        lock.split("[[package]]").skip(1).map(|entry| entry.lines().map(str::trim).collect()).collect();
    let egui_winit = packages
        .iter()
        .find(|lines| lines.contains(&"name = \"egui-winit\""))
        .unwrap_or_else(|| panic!("egui-winit is not in Cargo.lock"));
    assert!(
        egui_winit.iter().any(|line| line.starts_with("\"accesskit_winit")),
        "egui-winit is built without accesskit_winit, so a screen reader sees nothing of the window: \
         apps/retirecraft/Cargo.toml must turn on eframe's `accesskit` feature"
    );
}
