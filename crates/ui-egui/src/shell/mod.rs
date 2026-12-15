//! The app shell (docs/07 §11.1, §11.7): the frame every screen sits in. A view model ([`model`]), the screens of the
//! rail ([`screens`]), its commands ([`commands`]), the warnings store ([`warnings`]), the typed results of the operations it calls ([`results`]), Start's list of households ([`start`]), the Create form ([`create_view`], over [`model::create`]),
//! the operations' errors in words ([`errors`]) and the view ([`view`]).

pub mod commands;
pub mod create_view;
pub mod errors;
pub mod manage_view;
pub mod model;
pub mod results;
pub mod screens;
pub mod start;
pub mod view;
pub mod warnings;

pub use commands::ShellCommand;
pub use model::{Committed, HeldEdit, Intent, Manage, ManageAnswer, OpenAnswer, ShellModel, Source};
pub use screens::{Destination, Group, View};
pub use view::{AccentSeed, Region, Shell, change_label, key_overrides, manage_label, rail_tone};
