//! What can go wrong, each with the file it concerns (docs/07 §8.2).

use std::io;
use std::path::PathBuf;

use retirecraft_core::Issue;

/// A failure of the store. Every variant that concerns a file names it.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// No Documents folder, and no override.
    #[error("the Documents folder cannot be found; set RETIRECRAFT_DATA_DIR or pass --data-dir")]
    NoDocumentsFolder,
    /// A household id that cannot be a file name.
    #[error(
        "{0:?} is not a usable household id: use 1 to 64 lowercase letters, digits or '-', starting with a letter or digit"
    )]
    BadId(String),
    /// No household file of that id.
    #[error("there is no household {id:?} at {}", .path.display())]
    NotFound {
        /// The id asked for.
        id: String,
        /// The file that would hold it.
        path: PathBuf,
    },
    /// A file-system error.
    #[error("{}: {source}", .path.display())]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// A file over the size cap.
    #[error("{} is larger than the {limit} byte limit", .path.display())]
    TooLarge {
        /// The file.
        path: PathBuf,
        /// The cap.
        limit: u64,
    },
    /// Something that is not a plain file where a household file should be (a link, a device, a folder).
    #[error("{} is not a regular file", .path.display())]
    NotRegular {
        /// What was found.
        path: PathBuf,
    },
    /// A file that does not read as a household.
    #[error("{}: {message} (at {yaml_path}{})", .path.display(), position(*.line, *.column))]
    Parse {
        /// The file.
        path: PathBuf,
        /// Where in the YAML, such as `accounts[1].fee`; `.` for the whole document.
        yaml_path: String,
        /// The line, where the YAML reader knows it.
        line: Option<usize>,
        /// The column, where the YAML reader knows it.
        column: Option<usize>,
        /// What is wrong.
        message: String,
    },
    /// A file from a newer version: it is refused and never rewritten (R7).
    #[error("{} was written by a newer RetireCraft (schema version {found}; this one reads up to {supported}); it has not been changed", .path.display())]
    NewerSchema {
        /// The file.
        path: PathBuf,
        /// Its version.
        found: u32,
        /// The newest version this build reads.
        supported: u32,
    },
    /// A migration failed, or an old file has no migration.
    #[error("{} (schema version {from}) cannot be brought to version {to}: {message}", .path.display())]
    Migration {
        /// The file.
        path: PathBuf,
        /// Its version.
        from: u32,
        /// The version wanted.
        to: u32,
        /// Why.
        message: String,
    },
    /// The file changed since it was loaded (R8, `changed_on_disk`).
    #[error("changed_on_disk: {} has changed since it was loaded; nothing was written", .path.display())]
    ChangedOnDisk {
        /// The file.
        path: PathBuf,
    },
    /// Another writer holds the lock.
    #[error("{} is being written by another process; try again", .path.display())]
    Locked {
        /// The lock file.
        path: PathBuf,
    },
    /// A household that fails its checks; nothing was written.
    #[error("the household has {} problem(s) and was not saved", .0.len())]
    Invalid(Vec<Issue>),
    /// A household that would not read back as itself (a value YAML cannot hold, such as NaN); nothing was written.
    #[error("the household cannot be saved: {0}")]
    NotRepresentable(String),
    /// A household whose own `schema_version` is not the one this build writes.
    #[error("the household has schema version {found}; this build writes version {expected}")]
    WrongSchemaVersion {
        /// The household's version.
        found: u32,
        /// The version this build writes.
        expected: u32,
    },
}

fn position(line: Option<usize>, column: Option<usize>) -> String {
    match (line, column) {
        (Some(l), Some(c)) => format!(", line {l}, column {c}"),
        (Some(l), None) => format!(", line {l}"),
        _ => String::new(),
    }
}

impl StoreError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        StoreError::Io { path: path.into(), source }
    }
}
