//! What can go wrong running a command, as types (RFC-0018 §2.2).

use crate::confine::RootError;

/// A command failed (exit 1), or was refused before any work (exit 2).
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The roots an agent entry point needs were not given, or can't be used.
    #[error("{0}")]
    Roots(#[from] RootError),
    /// An operation failed.
    #[error("{0}")]
    Op(#[from] retirecraft_ops::OpError),
    /// Reading the client's messages or writing the server's replies failed.
    #[error("input or output failed: {0}")]
    Io(#[from] std::io::Error),
    /// The arguments were refused before any operation ran: JSON that is not JSON, or `--confirm` on an operation
    /// that is not destructive.
    #[error("{0}")]
    Usage(String),
    /// The token is not the one a preview of this change would give now: the change or the household's file is not
    /// what it was.
    #[error(
        "the preview token no longer matches: the change, or a file it read, has changed since the preview. \
         Preview again, and apply what it shows"
    )]
    PreviewChanged,
    /// An agent's path was refused by the confinement (docs/07 §9.4): the text names the path, the access and the
    /// roots.
    #[error("{0}")]
    Refused(String),
    /// A token was given, and applying the operation would not be a preview of anything.
    #[error("the operation gave no preview to check the token against")]
    NoPreview,
}

impl CliError {
    /// The stable code, for scripts: an operation's own, or the CLI's for a refusal it makes itself.
    pub fn code(&self) -> Option<&'static str> {
        match self {
            CliError::Op(op) => Some(op.code()),
            CliError::Usage(_) => Some("bad_arguments"),
            CliError::PreviewChanged => Some("preview_token_stale"),
            CliError::NoPreview => Some("no_preview"),
            CliError::Refused(_) => Some("path_refused"),
            CliError::Roots(_) | CliError::Io(_) => None,
        }
    }

    /// The line after `error: `: the code, then the English text.
    pub fn describe(&self) -> String {
        match self.code() {
            Some(code) => format!("{code}: {self}"),
            None => self.to_string(),
        }
    }
}
