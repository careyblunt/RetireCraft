//! RetireCraft desktop app: the craft-ui shell around the start view, with the translation system and the settings
//! wired from the start (docs/07 §11, §12). The CLI and the MCP server live in `retirecraft-cli`.

pub mod app;
pub mod i18n;
pub mod launch;
pub mod settings;

pub mod screenshot;
