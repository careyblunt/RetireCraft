//! Finding the data root, and noticing when it sits in a synced folder (docs/07 §8.1).

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use crate::error::StoreError;

/// The environment variable that overrides the default data root (docs/07 §8.1).
pub const DATA_DIR_VAR: &str = "RETIRECRAFT_DATA_DIR";

/// The folder the data root gets inside Documents.
pub const FOLDER_NAME: &str = "RetireCraft";

/// A service that copies a folder off the computer, which can interfere with atomic renames and lock files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncService {
    /// Microsoft OneDrive.
    OneDrive,
    /// Apple iCloud Drive.
    ICloudDrive,
    /// Dropbox.
    Dropbox,
}

/// The data root: `--data-dir` if given, else `RETIRECRAFT_DATA_DIR` if set and not empty, else `RetireCraft` in the
/// Documents known folder, which the platform's lookup finds even where Documents is redirected (into OneDrive, say).
/// Nothing is created.
pub fn locate(cli_override: Option<&Path>) -> Result<PathBuf, StoreError> {
    resolve(cli_override, std::env::var_os(DATA_DIR_VAR), dirs::document_dir())
}

/// [`locate`] with the environment and the known folder passed in.
pub fn resolve(
    cli_override: Option<&Path>,
    env_override: Option<OsString>,
    documents: Option<PathBuf>,
) -> Result<PathBuf, StoreError> {
    if let Some(dir) = cli_override.filter(|p| !p.as_os_str().is_empty()) {
        return Ok(dir.to_path_buf());
    }
    if let Some(dir) = env_override.filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    documents.map(|d| d.join(FOLDER_NAME)).ok_or(StoreError::NoDocumentsFolder)
}

/// The sync service whose folder holds `path`, if any, from the folder names on the path and from the roots the
/// services publish in the environment. The check is by name and does not touch the disk. The app reports the answer
/// and offers a local folder; it never moves anything (§8.1).
pub fn sync_service(path: &Path) -> Option<SyncService> {
    let roots: Vec<(SyncService, PathBuf)> = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(|var| std::env::var_os(var).filter(|v| !v.is_empty()))
        .map(|v| (SyncService::OneDrive, PathBuf::from(v)))
        .collect();
    sync_service_with(path, &roots)
}

/// [`sync_service`] with the roots passed in.
pub fn sync_service_with(path: &Path, roots: &[(SyncService, PathBuf)]) -> Option<SyncService> {
    for (service, root) in roots {
        if !root.as_os_str().is_empty() && path.starts_with(root) {
            return Some(*service);
        }
    }
    path.components().find_map(|c| match c {
        Component::Normal(name) => service_of(&name.to_string_lossy()),
        _ => None,
    })
}

fn service_of(name: &str) -> Option<SyncService> {
    let name = name.to_lowercase();
    if name == "onedrive" || name.starts_with("onedrive - ") || name.starts_with("onedrive-") {
        Some(SyncService::OneDrive)
    } else if name == "icloud drive" || name == "iclouddrive" || name == "com~apple~clouddocs" {
        Some(SyncService::ICloudDrive)
    } else if name == "dropbox" || name.starts_with("dropbox (") {
        Some(SyncService::Dropbox)
    } else {
        None
    }
}
