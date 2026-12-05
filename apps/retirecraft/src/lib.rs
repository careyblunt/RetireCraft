//! RetireCraft desktop app: the app shell of `retirecraft-ui` in the craft-ui runtime, with the translation system and
//! the settings wired from the start (docs/07 §11, §12). The CLI and the MCP server live in `retirecraft-cli`.

pub mod app;
pub mod launch;
pub mod settings;

/// The translation system, which lives with the screens in `retirecraft-ui` so they share one catalogue.
pub use retirecraft_ui::i18n;

pub mod screenshot;
pub mod script;
