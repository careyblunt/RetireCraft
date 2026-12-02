//! The write lock: a file held only for the length of one write, which readers never take (docs/07 §8.2).

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::StoreError;

/// A lock older than this is stale and is taken over.
pub const STALE_AFTER: Duration = Duration::from_secs(30);

/// A held lock. Dropping it removes the file.
#[derive(Debug)]
pub struct Lock {
    path: PathBuf,
    /// Whether a stale lock was taken over to get this one, which the caller reports in its log.
    pub took_over_stale: bool,
}

impl Lock {
    /// Takes the lock at `path`, or says who has it.
    pub fn acquire(path: &Path) -> Result<Lock, StoreError> {
        let mut took_over_stale = false;
        for _ in 0..3 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let body = format!("{}\n{}\n", std::process::id(), now_millis());
                    file.write_all(body.as_bytes()).map_err(|e| StoreError::io(path, e))?;
                    return Ok(Lock { path: path.to_path_buf(), took_over_stale });
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if !is_stale(path) {
                        return Err(StoreError::Locked { path: path.to_path_buf() });
                    }
                    // Rename first: of two writers taking over, only one rename succeeds.
                    let aside = path.with_extension(format!("stale-{}-{}", std::process::id(), now_millis()));
                    match fs::rename(path, &aside) {
                        Ok(()) => {
                            let _ = fs::remove_file(&aside);
                            took_over_stale = true;
                        }
                        Err(e) if e.kind() == ErrorKind::NotFound => {}
                        Err(_) => return Err(StoreError::Locked { path: path.to_path_buf() }),
                    }
                }
                Err(e) => return Err(StoreError::io(path, e)),
            }
        }
        Err(StoreError::Locked { path: path.to_path_buf() })
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Whether the lock at `path` is stale: its writer is gone, or it is older than [`STALE_AFTER`]. A lock that cannot be
/// read is judged by the file's age.
fn is_stale(path: &Path) -> bool {
    let now = now_millis();
    let body = fs::read_to_string(path).unwrap_or_default();
    let mut lines = body.lines();
    let pid = lines.next().and_then(|l| l.trim().parse::<u32>().ok());
    let stamp = lines.next().and_then(|l| l.trim().parse::<u128>().ok());
    if let Some(pid) = pid
        && !process_may_exist(pid)
    {
        return true;
    }
    let written = stamp.or_else(|| {
        let modified = fs::metadata(path).ok()?.modified().ok()?;
        modified.duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis())
    });
    match written {
        Some(then) => now.saturating_sub(then) > STALE_AFTER.as_millis(),
        None => true,
    }
}

/// Whether process `pid` may still be running. Only Linux lets this be asked without platform code; elsewhere the age
/// alone decides, so the answer is "may exist".
fn process_may_exist(pid: u32) -> bool {
    let proc = Path::new("/proc");
    if cfg!(target_os = "linux") && proc.is_dir() {
        return proc.join(pid.to_string()).exists();
    }
    true
}

/// Milliseconds since the Unix epoch.
pub fn now_millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or_default()
}
