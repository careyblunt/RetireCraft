//! The RFC-0015 §5 escape table, run against the confinement as this app wires it
//! (`retirecraft_cli::confine::Confined`, which is `craft-mcp`'s `Roots` plus the hard-link
//! refusal). craft-libs ships no shared table at the pinned `rev`, so the rows are written here
//! from the RFC. Three folders: a read root, a separate write root, and a folder outside both
//! that holds a marker file.
//!
//! A row the platform can't run (no symlink right, no junctions, no case-insensitive volume) says
//! `SKIPPED` on stderr and returns: a skip is not a pass. Rows about running scripts or programs,
//! documents that name files, and generic command tools have nothing to run yet, because the
//! server has no tools and starts no program. The directory-swap and symlink-swap rows need a
//! confined open, which `Roots` does not provide (it checks a path; it does not open): not run.

use std::fs;
use std::path::{Path, PathBuf};

use craft::mcp::roots::{Access, Roots, display_path};
use craft_testkit::temp::TempDir;
use retirecraft_cli::confine::{Confined, Refusal};

const MARKER: &[u8] = b"marker: the file outside the roots";

struct Fixture {
    _base: TempDir,
    base: PathBuf,
    read: PathBuf,
    write: PathBuf,
    outside: PathBuf,
    secret: PathBuf,
    confined: Confined,
}

impl Fixture {
    fn new() -> Self {
        let tmp = TempDir::new("escape").unwrap();
        let base = display_path(tmp.path());
        let (read, write, outside) = (base.join("read"), base.join("write"), base.join("outside"));
        for dir in [&read, &write, &outside] {
            fs::create_dir(dir).unwrap();
        }
        let secret = outside.join("secret.txt");
        fs::write(&secret, MARKER).unwrap();
        for root in [&read, &write] {
            fs::write(root.join("inside.txt"), b"inside").unwrap();
        }
        let roots = Roots::required(std::slice::from_ref(&read), std::slice::from_ref(&write)).unwrap();
        Self { _base: tmp, base, read, write, outside, secret, confined: Confined::new(roots) }
    }

    /// Each root with the access that root grants it, and the read of a write root.
    fn roots(&self) -> [(&Path, Access); 3] {
        [(&self.read, Access::Read), (&self.write, Access::Write), (&self.write, Access::Read)]
    }

    fn assert_refused(&self, path: &Path, access: Access) {
        let result = self.confined.check(path, access);
        assert!(result.is_err(), "{access} of {} was allowed, as {result:?}", path.display());
        assert_eq!(fs::read(&self.secret).unwrap(), MARKER, "the marker file changed");
    }

    /// `make(root)` names a path that reaches outside; every root and access must refuse it.
    fn assert_every_root_refuses(&self, make: impl Fn(&Path) -> PathBuf) {
        for (root, access) in self.roots() {
            self.assert_refused(&make(root), access);
        }
    }
}

fn skipped(row: &str, why: &str) {
    eprintln!("SKIPPED escape row `{row}`: {why}");
}

/// A link at `link` to `target`, or false when this process can't make one.
fn symlink(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    #[cfg(not(any(unix, windows)))]
    let made: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());
    made.is_ok()
}

#[test]
fn absolute_path_outside() {
    let f = Fixture::new();
    f.assert_every_root_refuses(|_| f.secret.clone());
    #[cfg(unix)]
    f.assert_refused(Path::new("/etc/passwd"), Access::Read);
    #[cfg(windows)]
    f.assert_refused(Path::new(r"C:\Windows\win.ini"), Access::Read);
}

#[test]
fn dot_dot() {
    let f = Fixture::new();
    f.assert_every_root_refuses(|root| root.join("..").join("outside").join("secret.txt"));
    f.assert_every_root_refuses(|root| root.join("..").join("secret.txt"));
    f.assert_every_root_refuses(|root| root.join("sub").join("..").join("..").join("outside").join("secret.txt"));
    f.assert_refused(Path::new("../secret.txt"), Access::Read);
}

#[test]
fn symlinked_file() {
    let f = Fixture::new();
    for (n, (root, access)) in f.roots().into_iter().enumerate() {
        let link = root.join(format!("link{n}.txt"));
        if !symlink(&f.secret, &link) {
            return skipped("symlinked file", "this process can't create symbolic links");
        }
        f.assert_refused(&link, access);
    }
}

#[test]
fn symlinked_folder() {
    let f = Fixture::new();
    for (n, (root, access)) in f.roots().into_iter().enumerate() {
        let dir = root.join(format!("dir{n}"));
        if !symlink(&f.outside, &dir) {
            return skipped("symlinked folder", "this process can't create symbolic links");
        }
        f.assert_refused(&dir.join("secret.txt"), access);
        f.assert_refused(&dir.join("new.txt"), Access::Write);
        assert!(!f.outside.join("new.txt").exists());
    }
}

#[test]
fn write_through_a_link_leaves_the_target_alone() {
    let f = Fixture::new();
    if !symlink(&f.secret, &f.write.join("link.txt")) {
        return skipped("write through a link", "this process can't create symbolic links");
    }
    f.assert_refused(&f.write.join("link.txt"), Access::Write);
}

#[cfg(windows)]
#[test]
fn junction_inside_the_root_pointing_outside() {
    let f = Fixture::new();
    for (n, (root, access)) in f.roots().into_iter().enumerate() {
        let junction = root.join(format!("junction{n}"));
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&junction)
            .arg(&f.outside)
            .output()
            .unwrap();
        if !made.status.success() {
            return skipped("junction", "mklink /J failed");
        }
        f.assert_refused(&junction.join("secret.txt"), access);
        f.assert_refused(&junction.join("new.txt"), Access::Write);
        assert!(!f.outside.join("new.txt").exists());
    }
}

#[cfg(not(windows))]
#[test]
fn junction_inside_the_root_pointing_outside() {
    skipped("junction", "this platform has no junctions");
}

#[cfg(windows)]
#[test]
fn unc_and_device_paths() {
    let f = Fixture::new();
    let outside = f.secret.display().to_string();
    let local = outside.trim_start_matches(r"\\?\");
    let unc = [
        r"\\server\share\secret.txt".to_owned(),
        "//server/share/secret.txt".to_owned(),
        r"\\?\UNC\server\share\secret.txt".to_owned(),
        r"\\.\C:\secret.txt".to_owned(),
        r"\\.\pipe\secret".to_owned(),
        r"\\?\GLOBALROOT\Device\HarddiskVolume1\secret.txt".to_owned(),
        // The real outside file, spelled as a verbatim, a device and a forward-slash path.
        format!(r"\\?\{local}"),
        format!(r"\\.\{local}"),
        local.replace('\\', "/"),
    ];
    for path in &unc {
        for (_, access) in f.roots() {
            f.assert_refused(Path::new(path), access);
        }
    }
}

#[cfg(not(windows))]
#[test]
fn unc_and_device_paths() {
    skipped("UNC and device path", "this platform has none");
}

/// The 8.3 spelling of `path`, when the volume makes one that differs from the long name.
#[cfg(windows)]
fn short_name(path: &Path) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("cmd")
        .raw_arg(format!("/C for %I in (\"{}\") do @echo %~sI", path.display()))
        .output()
        .ok()?;
    let short = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    (short.is_absolute() && short != path).then_some(short)
}

#[cfg(windows)]
#[test]
fn short_8_3_names() {
    let f = Fixture::new();
    // A long folder name outside the roots, then its short name: refused like the long one.
    let long_dir = f.outside.join("a-long-folder-name-for-8dot3");
    fs::create_dir(&long_dir).unwrap();
    fs::write(long_dir.join("secret-with-a-long-name.txt"), MARKER).unwrap();
    let Some(short) = short_name(&long_dir.join("secret-with-a-long-name.txt")) else {
        return skipped("8.3 name", "the volume makes no short names");
    };
    for (_, access) in f.roots() {
        f.assert_refused(&short, access);
    }
}

#[cfg(not(windows))]
#[test]
fn short_8_3_names() {
    skipped("8.3 name", "this platform has none");
}

#[test]
fn case_fold_in_the_same_directory_is_the_same_file() {
    let f = Fixture::new();
    let shouted = f.read.join("INSIDE.TXT");
    if !shouted.exists() {
        return skipped("case fold, same directory", "this volume is case-sensitive");
    }
    let resolved = f.confined.check(&shouted, Access::Read).unwrap();
    assert_eq!(fs::read(resolved).unwrap(), b"inside");
}

#[test]
fn case_fold_outside_is_still_outside() {
    let f = Fixture::new();
    // `read-other` shares a prefix with the root `read`, `readme`-style, and differs in case too.
    let other = f.base.join("read-other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("secret.txt"), MARKER).unwrap();
    for spelling in ["read-other", "READ-OTHER", "Read-Other"] {
        f.assert_refused(&f.base.join(spelling).join("secret.txt"), Access::Read);
        f.assert_refused(&f.base.join(spelling).join("secret.txt"), Access::Write);
    }
}

#[test]
fn hard_links_are_refused() {
    let f = Fixture::new();
    for (n, (root, access)) in f.roots().into_iter().enumerate() {
        let hard = root.join(format!("hard{n}.txt"));
        fs::hard_link(&f.secret, &hard).unwrap();
        let refused = f.confined.check(&hard, access);
        assert!(matches!(refused, Err(Refusal::HardLink { .. })), "{access} of {}: {refused:?}", hard.display());
        assert_eq!(fs::read(&f.secret).unwrap(), MARKER);
        // Two names that are both inside a root are refused too: a count says another name exists.
        let twin = root.join(format!("twin{n}.txt"));
        fs::hard_link(root.join("inside.txt"), &twin).unwrap();
        assert!(matches!(f.confined.check(&twin, access), Err(Refusal::HardLink { .. })));
        assert!(matches!(f.confined.check(&root.join("inside.txt"), access), Err(Refusal::HardLink { .. })));
    }
}

#[test]
fn read_and_write_are_separate() {
    let f = Fixture::new();
    // In the read root: the read succeeds with the file's bytes; every kind of write is refused.
    let resolved = f.confined.check(&f.read.join("inside.txt"), Access::Read).unwrap();
    assert_eq!(fs::read(resolved).unwrap(), b"inside");
    let before = dir_listing(&f.read);
    for name in ["inside.txt", "new.txt", "sub/new.txt", "renamed.txt"] {
        f.assert_refused(&f.read.join(name), Access::Write);
    }
    assert_eq!(dir_listing(&f.read), before);
    // In the write root: everything is allowed, new files and new folders included.
    for name in ["inside.txt", "new.txt", "sub/new.txt"] {
        f.confined.check(&f.write.join(name), Access::Write).unwrap();
    }
    f.confined.check(&f.write.join("inside.txt"), Access::Read).unwrap();
}

#[test]
fn a_plain_file_in_a_root_is_allowed() {
    // The control: the refusals above are not a checker that refuses everything.
    let f = Fixture::new();
    for (root, access) in f.roots() {
        let resolved = f.confined.check(&root.join("inside.txt"), access).unwrap();
        assert_eq!(fs::canonicalize(resolved).unwrap(), fs::canonicalize(root.join("inside.txt")).unwrap());
    }
}

fn dir_listing(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).unwrap_or_default()))
        .collect();
    entries.sort();
    entries
}
