//! The app shell (docs/07 §11.1, §11.7): the frame every screen sits in. A view model ([`model`]), the screens of the
//! rail ([`screens`]), its commands ([`commands`]), the warnings store ([`warnings`]), the typed results of the operations it calls ([`results`]),
//! the operations' errors in words ([`errors`]) and the view ([`view`]).

pub mod commands;
pub mod errors;
pub mod model;
pub mod results;
pub mod screens;
pub mod view;
pub mod warnings;

pub use commands::ShellCommand;
pub use model::{Committed, HeldEdit, Intent, OpenAnswer, ShellModel, Source};
pub use screens::{Destination, Group, View};
pub use view::{AccentSeed, Region, Shell, key_overrides, rail_tone};
