//! Path confinement as this app wires it: `craft-mcp`'s [`Roots`] plus the hard-link refusal
//! RFC-0015 §1.8 asks of every app.
//!
//! [`Roots::check`] resolves symlinks, `..`, junctions, UNC and device paths and compares the
//! result with the roots. It can't see a hard link, because a hard link is an ordinary name for the
//! same file, so [`Confined::check`] also refuses an existing file with more than one name.
//! Nothing in the app opens a file yet; the operations that will (a history import, a figures
//! check, exports) take their paths through here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use craft::mcp::roots::{Access, AccessError, Roots};

/// Why a path was refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// The path is outside the roots, or is not a usable path (`craft-mcp`'s refusal, which names
    /// the path, the kind of access and the roots).
    #[error("{0}")]
    Roots(#[from] AccessError),
    /// The file has more than one name, so another name may be outside the roots.
    #[error("{} is a hard link, or has one: it has {links} names, and a name outside the roots would reach the same file", path.display())]
    HardLink { path: PathBuf, links: u64 },
    /// The file's link count could not be read, so it can't be trusted.
    #[error("the links of {} could not be counted: {source}", path.display())]
    Unreadable { path: PathBuf, source: io::Error },
}

/// The roots an agent entry point is confined to.
#[derive(Debug)]
pub struct Confined {
    roots: Roots,
}

impl Confined {
    pub fn new(roots: Roots) -> Self {
        Self { roots }
    }

    pub fn roots(&self) -> &Roots {
        &self.roots
    }

    /// `Roots::check`, with RFC-0015 §1.1 added: a write root can also be read, which `craft-mcp`
    /// does not do (it checks a read against the read roots only).
    fn resolve(&self, path: &Path, access: Access) -> Result<PathBuf, AccessError> {
        match (self.roots.check(path, access), access) {
            (Err(read_refusal), Access::Read) => self.roots.check(path, Access::Write).map_err(|_| read_refusal),
            (checked, _) => checked,
        }
    }

    /// The resolved path, if `path` may be used for `access`. A file that exists must have one
    /// name only. A path that does not exist yet is checked through its nearest existing parent.
    pub fn check(&self, path: &Path, access: Access) -> Result<PathBuf, Refusal> {
        let resolved = self.resolve(path, access)?;
        match fs::metadata(&resolved) {
            Ok(meta) if meta.is_file() => {
                let links =
                    link_count(&resolved).map_err(|source| Refusal::Unreadable { path: resolved.clone(), source })?;
                if links > 1 {
                    return Err(Refusal::HardLink { path: resolved, links });
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(Refusal::Unreadable { path: resolved, source }),
        }
        Ok(resolved)
    }
}

#[cfg(unix)]
fn link_count(path: &Path) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(fs::metadata(path)?.nlink())
}

#[cfg(windows)]
fn link_count(path: &Path) -> io::Result<u64> {
    let file = fs::File::open(path)?;
    Ok(winapi_util::file::information(&file)?.number_of_links())
}

#[cfg(not(any(unix, windows)))]
fn link_count(_path: &Path) -> io::Result<u64> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "this platform can't report link counts"))
}
