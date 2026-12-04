//! Path confinement as this app wires it: `craft-mcp`'s [`Roots`] plus what RFC-0015 asks of an
//! app that `Roots` does not do at the pinned `rev`.
//!
//! - **Open-based** (RFC-0015 §4): [`Confined::open_read`] and [`Confined::create_write`] return an
//!   opened [`File`]. No method returns a path to open later, and `Roots` is not handed out.
//! - **Hard links** (§1.8): after opening a regular file, its link count is read from the handle,
//!   and a file with more than one name is refused. A file is never emptied before that check.
//!   [`Confined::new`] refuses a root on a volume that cannot report link counts.
//! - **A write root can also be read** (§1.1), and **a relative path is resolved against the first
//!   write root**, or the first read root when there is none (§1.6).
//! - **A refusal names the roots** of both kinds (§1.7).
//!
//! The path is still checked by `Roots` and then opened, so another program that swaps a folder
//! for a link between the two steps can reach outside the roots (`craft-mcp`'s documented limit).
//! A root must not be writable by anyone the boundary protects against.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use craft::mcp::roots::{Access, AccessError, Roots};

/// Why a path was refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// The path is outside the roots, or is not a usable path.
    #[error("{0}")]
    Roots(#[from] AccessError),
    /// The file has more than one name, so another name may be outside the roots.
    #[error("{} has {links} names (a hard link): a name outside the roots would reach the same file", path.display())]
    HardLink { path: PathBuf, links: u64 },
    /// The path is not a regular file.
    #[error("{} is not a regular file", path.display())]
    NotAFile { path: PathBuf },
    /// The file could not be opened or its link count read, so it cannot be trusted.
    #[error("{} could not be opened safely: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// Why the roots cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum RootError {
    /// A root is not usable (it does not exist, is not a folder, or breaks a name rule).
    #[error("{0}")]
    Roots(#[from] AccessError),
    /// The volume of a root cannot report link counts, so hard links in it cannot be refused.
    #[error("the root {} can't be used: its volume can't report link counts, so hard links in it can't be refused ({reason})", root.display())]
    NoLinkCounts { root: PathBuf, reason: String },
}

/// The roots an agent entry point is confined to.
#[derive(Debug)]
pub struct Confined {
    roots: Roots,
}

impl Confined {
    /// Confine to `roots`. Each root is probed once, now: two temporary files are made in it, one
    /// a hard link of the other, and removed again, and the link count must read 2. This happens
    /// at startup, before any agent access, and also in read roots, because it is a property of
    /// the volume.
    pub fn new(roots: Roots) -> Result<Self, RootError> {
        for root in roots.read().iter().chain(roots.write()) {
            probe_link_counts(root).map_err(|reason| RootError::NoLinkCounts { root: root.clone(), reason })?;
        }
        Ok(Self { roots })
    }

    /// One line naming the roots, for server instructions and logs.
    pub fn describe(&self) -> String {
        self.roots.describe()
    }

    /// Open the existing regular file `path` for reading. `path` may be inside a read root or a
    /// write root.
    pub fn open_read(&self, path: &Path) -> Result<File, Refusal> {
        let resolved = self.resolve(path, Access::Read)?;
        // A folder can't be opened as a file on Windows, which would read as an I/O failure: say what it is. The
        // check on the opened handle below still decides for anything that is opened.
        if fs::metadata(&resolved).is_ok_and(|meta| meta.is_dir()) {
            return Err(Refusal::NotAFile { path: resolved });
        }
        let file = File::open(&resolved).map_err(|source| Refusal::Io { path: resolved.clone(), source })?;
        verify_one_name(&file, &resolved)?;
        Ok(file)
    }

    /// Open `path` inside a write root for writing, creating it when it does not exist and
    /// emptying it when it does. The file is emptied only after its link count has been checked.
    pub fn create_write(&self, path: &Path) -> Result<File, Refusal> {
        let resolved = self.resolve(path, Access::Write)?;
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&resolved)
            .map_err(|source| Refusal::Io { path: resolved.clone(), source })?;
        verify_one_name(&file, &resolved)?;
        file.set_len(0).map_err(|source| Refusal::Io { path: resolved, source })?;
        Ok(file)
    }

    /// `Roots::check` with §1.6 and §1.1 added, and a refusal that names both kinds of root.
    fn resolve(&self, path: &Path, access: Access) -> Result<PathBuf, AccessError> {
        let joined;
        let path = if path.is_relative() {
            let base = self.roots.write().first().or_else(|| self.roots.read().first());
            joined = base.map(|b| b.join(path));
            joined.as_deref().unwrap_or(path)
        } else {
            path
        };
        let all_roots = |refusal: AccessError| match refusal {
            AccessError::Outside { access, path, .. } => {
                AccessError::Outside { access, path, roots: self.roots.describe() }
            }
            other => other,
        };
        match self.roots.check(path, access) {
            Err(refusal) if access == Access::Read => {
                self.roots.check(path, Access::Write).map_err(|_| all_roots(refusal))
            }
            Err(refusal) => Err(all_roots(refusal)),
            Ok(resolved) => Ok(resolved),
        }
    }
}

/// Refuse a file that is not a regular file or has more than one name, reading the count from the
/// open handle.
fn verify_one_name(file: &File, path: &Path) -> Result<(), Refusal> {
    let io_error = |source| Refusal::Io { path: path.to_path_buf(), source };
    if !file.metadata().map_err(io_error)?.is_file() {
        return Err(Refusal::NotAFile { path: path.to_path_buf() });
    }
    let links = link_count(file).map_err(io_error)?;
    if links > 1 {
        return Err(Refusal::HardLink { path: path.to_path_buf(), links });
    }
    Ok(())
}

fn probe_link_counts(root: &Path) -> Result<(), String> {
    let (a, b) = (root.join(".retirecraft-link-probe-a"), root.join(".retirecraft-link-probe-b"));
    let outcome = (|| -> io::Result<u64> {
        fs::write(&a, b"")?;
        fs::hard_link(&a, &b)?;
        link_count(&File::open(&a)?)
    })();
    let _ = fs::remove_file(&b);
    let _ = fs::remove_file(&a);
    match outcome {
        Ok(2) => Ok(()),
        Ok(n) => Err(format!("a file with two names reports {n}")),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(unix)]
fn link_count(file: &File) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink())
}

/// `GetFileInformationByHandle` on the handle that is already open. A file another process holds
/// with no sharing can't be opened for reading, and is refused: that fails closed.
#[cfg(windows)]
fn link_count(file: &File) -> io::Result<u64> {
    Ok(winapi_util::file::information(file)?.number_of_links())
}

#[cfg(not(any(unix, windows)))]
fn link_count(_file: &File) -> io::Result<u64> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "this platform can't report link counts"))
}
