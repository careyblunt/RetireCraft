---
issue: 319
title: The Linux desktop window does not hand its accessibility tree to AT-SPI
headless: yes. The CLI and MCP server have no window; everything the window shows is reachable through them on every platform.
---

- On Windows and macOS `apps/retirecraft` turns on eframe's `accesskit` feature, so UI Automation and NSAccessibility get the tree egui builds each frame. On Linux it does not, so a screen reader (Orca) finds nothing in the window.
- The cause is a licence, not code. The egui fork's workspace takes `accesskit_winit` with its default features, which turn on winit's Wayland backend. That brings `wayland-protocols-plasma`, which declares MIT but generates Rust code from bundled KDE protocol files, 17 of them LGPL-2.1-or-later and 10 MIT-CMU; neither licence is on the allowlist (AGENTS.md rule 26).
- The fix belongs in storytold/egui: `accesskit_winit = { version = "0.34", default-features = false, features = ["accesskit_unix", "async-io", "rwh_06"] }`. The lead raises it there. Once the fork carries it and craft-libs pins it, the `cfg` on the eframe dependency in `apps/retirecraft/Cargo.toml` and on the guard in `src/main.rs` can be widened to Linux.
