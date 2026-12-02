//! Refusing links where the store writes (docs/07 §8.2, RFC-0015 §1.5): a link planted where the store writes would
//! send a write outside the data root, so every destination and every folder under the root is looked at before it is
//! written, and a link is refused, not followed. A junction counts as a link on Windows.

use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::Path;

use crate::error::StoreError;

/// Whether `meta` describes a symbolic link or a Windows reparse point (a junction, a mount point).
pub(crate) fn is_link(meta: &Metadata) -> bool {
    meta.file_type().is_symlink() || reparse_point(meta)
}

#[cfg(windows)]
fn reparse_point(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn reparse_point(_: &Metadata) -> bool {
    false
}

/// Fails unless `path` is absent or a plain file: a destination is never a link, a folder or a device.
pub(crate) fn plain_file_or_absent(path: &Path) -> Result<(), StoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) || !meta.is_file() => Err(StoreError::NotRegular { path: path.to_path_buf() }),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(StoreError::io(path, e)),
    }
}

/// Makes sure `path` is a folder, creating it (its parent must exist) when it is absent. A link in its place is refused.
pub(crate) fn ensure_dir(path: &Path) -> Result<(), StoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) || !meta.is_dir() => Err(StoreError::NotRegular { path: path.to_path_buf() }),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => fs::create_dir(path).map_err(|e| StoreError::io(path, e)),
        Err(e) => Err(StoreError::io(path, e)),
    }
}
