//! The write lock: an operating-system lock on `<id>.lock`, held only for the length of one write, which readers never
//! take (docs/07 §8.2).
//!
//! The system releases the lock when its holder ends, however it ends, so there is nothing to take over: a lock that
//! cannot be taken is held by a live writer. The file itself stays; it is never deleted, because deleting it while
//! another process is opening it would let two writers each hold "the" lock on different files. It holds the process id
//! and the time of the last writer, for a person looking.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::StoreError;
use crate::guard;

/// A held lock. Dropping it releases it.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

impl Lock {
    /// Takes the lock at `path`, or says it is held. A link at `path` is refused.
    pub fn acquire(path: &Path) -> Result<Lock, StoreError> {
        guard::plain_file_or_absent(path)?;
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| StoreError::io(path, e))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(StoreError::Locked { path: path.to_path_buf() }),
            Err(TryLockError::Error(e)) => return Err(StoreError::io(path, e)),
        }
        // Who holds it is for a person to read; failing to say is not a reason to refuse the write.
        let body = format!("{}\n{}\n", std::process::id(), now_millis());
        if file.set_len(0).is_ok() {
            let _ = file.write_all(body.as_bytes());
        }
        Ok(Lock { _file: file })
    }
}

/// Milliseconds since the Unix epoch.
pub fn now_millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or_default()
}
