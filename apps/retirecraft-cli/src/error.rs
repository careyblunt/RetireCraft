//! What can go wrong running a command, as types (RFC-0018 §2.2).

use crate::confine::RootError;

/// A command failed (exit 1). A usage error is clap's, and exits 2.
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
}
