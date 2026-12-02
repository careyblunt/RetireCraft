//! RetireCraft desktop app: the craft-ui shell around the start view and the projection screen, with the translation
//! system and the settings wired from the start (docs/07 §11, §12). The CLI and the MCP server live in `retirecraft-cli`.

pub mod app;
pub mod launch;
pub mod settings;

/// The translation system, which lives with the screens in `retirecraft-ui` so they share one catalogue.
pub use retirecraft_ui::i18n;

pub mod screenshot;
