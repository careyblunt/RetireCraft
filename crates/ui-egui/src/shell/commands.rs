//! The shell's commands (AGENTS.md rule 14): registered with craft-ui's command board, so a key chord, the control that
//! shows the command and the automation interface all run the same thing. The window hands what fired to
//! [`Shell::run`](super::Shell::run).

use craft::ui::contract::CommandSet;

/// A command of the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, CommandSet)]
#[command(prefix = "shell")]
pub enum ShellCommand {
    /// Opens Preferences, on its Settings tab: Ctrl+, (Cmd+, on macOS), as other Craft apps bind it.
    #[command(label = "Preferences", icon = "adjustments", default = "Cmd+,")]
    Preferences,
}
