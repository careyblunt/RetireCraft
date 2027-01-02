//! `retirecraft-ui`: RetireCraft's screens in craft-ui (docs/07 §11), the shell they sit in, and the translation system
//! every word of the desktop app goes through (§12.2). The screens reach the core and the packs only through
//! `retirecraft-ops` (R1).

pub mod basis_switch;
pub mod chart;
pub mod flat;
pub mod format;
pub mod header;
pub mod i18n;
pub mod outline;
pub mod overview;
pub mod packs;
pub mod panel;
pub(crate) mod pass;
pub mod projection;
pub(crate) mod run_guard;
pub mod screens;
pub mod sentences;
pub mod shell;
pub mod spendable;
pub mod still_paying;
pub mod tile;
pub mod uncertainty;

pub use projection::ProjectionScreen;
pub use shell::{Shell, ShellModel};
pub use uncertainty::UncertaintyScreen;
