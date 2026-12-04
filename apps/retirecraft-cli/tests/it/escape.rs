//! The RFC-0015 §5 escape table, run against the confinement as this app wires it
//! (`retirecraft_cli::confine::Confined`: `craft-mcp`'s `Roots`, opened files, and the hard-link
//! refusal). craft-libs ships no shared table at the pinned `rev`, so the rows are written here
//! from the RFC. Three folders: a read root, a separate write root, and a folder outside both
//! that holds a marker file.
//!
//! A row that does not exist on a platform (junctions, UNC paths and 8.3 names off Windows; case
//! folding on a case-sensitive platform) is compiled only where it exists, so it is not listed
//! as passing elsewhere. A row that should run but cannot be set up (a symlink without the right
//! to make one, a volume without short names) **fails**, with how to fix the machine: a skip is
//! not a pass (RFC-0015 §5).
//!
//! Every row that reads also runs through the MCP tools that take a path, `import_history` and
//! `check_figures` (§9.4): each must refuse it with `path_refused` and leave the marker alone. No tool writes
//! a file yet (the exports answer `not_yet`), so the write rows run against `Confined` only.
//!
//! Not in this table because nothing exists to run them against yet: the generic-tool, the
//! paths-inside-a-document and the refused-feature rows (no tool takes a generic path or a
//! document that names paths, and the server starts no program), and the directory-swap and
//! symlink-swap rows (they need a confined open that holds the directory handle; `Roots` checks a
//! path and then `Confined` opens it).

use std::cell::RefCell;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use craft::mcp::roots::{Access, Roots, display_path};
use craft::mcp_server::Tools;
use craft_testkit::temp::TempDir;
use retirecraft_cli::confine::{Confined, Refusal};
use retirecraft_cli::mcp::RetireTools;
use serde_json::json;

const MARKER: &[u8] = b"marker: the file outside the roots";

struct Fixture {
    _base: TempDir,
    base: PathBuf,
    read: PathBuf,
    write: PathBuf,
    outside: PathBuf,
    secret: PathBuf,
    confined: Confined,
    /// The MCP tools over the same roots, each with its own `Confined`.
    tools: RefCell<RetireTools>,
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
        let confined = Confined::new(roots).unwrap();
        let again = Roots::required(std::slice::from_ref(&read), std::slice::from_ref(&write)).unwrap();
        let tools = RefCell::new(RetireTools::new(Confined::new(again).unwrap(), Some(base.join("data"))));
        Self { _base: tmp, base, read, write, outside, secret, confined, tools }
    }

    /// Each tool that reads a path given `path` (`import_history`, and `check_figures`, #135): refused with
    /// `path_refused`, and the marker file is unchanged.
    fn assert_tool_refuses(&self, path: &Path) {
        let path_text = path.to_str().unwrap();
        for (tool, arguments) in [
            ("import_history", json!({"path": path_text})),
            ("check_figures", json!({"path": path_text, "pack": "flat"})),
        ] {
            let result = self.tools.borrow_mut().call(tool, &arguments);
            assert_eq!(result["isError"], true, "{tool} of {} was allowed: {result}", path.display());
            assert_eq!(result["structuredContent"]["error"]["code"], "path_refused", "{tool}: {result}");
            assert_eq!(fs::read(&self.secret).unwrap(), MARKER, "the marker file changed");
        }
    }

    /// Each root with the access that root grants it, and the read of a write root.
    fn roots(&self) -> [(&Path, Access); 3] {
        [(&self.read, Access::Read), (&self.write, Access::Write), (&self.write, Access::Read)]
    }

    fn attempt(&self, path: &Path, access: Access) -> Result<fs::File, Refusal> {
        match access {
            Access::Read => self.confined.open_read(path),
            Access::Write => self.confined.create_write(path),
        }
    }

    /// The call is refused, and the marker file outside is unchanged and not used. A read is also
    /// refused by the MCP tool that reads a path.
    fn assert_refused(&self, path: &Path, access: Access) {
        let result = self.attempt(path, access);
        assert!(result.is_err(), "{access} of {} was allowed", path.display());
        assert_eq!(fs::read(&self.secret).unwrap(), MARKER, "the marker file changed");
        if access == Access::Read {
            self.assert_tool_refuses(path);
        }
    }

    /// `make(root)` names a path that reaches outside; every root and access must refuse it.
    fn assert_every_root_refuses(&self, make: impl Fn(&Path) -> PathBuf) {
        for (root, access) in self.roots() {
            self.assert_refused(&make(root), access);
        }
    }
}

/// A link at `link` to `target`. Fails the test, saying how to fix the machine, when it can't.
fn symlink(target: &Path, link: &Path) {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    if let Err(e) = made {
        panic!(
            "this process can't create symbolic links ({e}), so this escape row can't run. On Windows turn on Developer Mode \
             (Settings > System > For developers) or run as administrator"
        );
    }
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
}

#[test]
fn relative_paths_start_at_the_first_write_root() {
    let f = Fixture::new();
    // `..` relative to the write root reaches the base folder, which holds `outside`.
    for relative in ["../outside/secret.txt", "../secret.txt", "sub/../../outside/secret.txt"] {
        f.assert_refused(Path::new(relative), Access::Read);
        f.assert_refused(Path::new(relative), Access::Write);
    }
    // A relative name is the file in the write root, not one in the working directory.
    let mut text = String::new();
    f.confined.open_read(Path::new("inside.txt")).unwrap().read_to_string(&mut text).unwrap();
    assert_eq!(text, "inside");
    f.confined.create_write(Path::new("created.txt")).unwrap();
    assert!(f.write.join("created.txt").is_file());
    assert!(!f.read.join("created.txt").exists());
}

#[test]
fn symlinked_file() {
    let f = Fixture::new();
    for (n, (root, access)) in f.roots().into_iter().enumerate() {
        let link = root.join(format!("link{n}.txt"));
        symlink(&f.secret, &link);
        f.assert_refused(&link, access);
    }
}

#[test]
fn symlinked_folder() {
    let f = Fixture::new();
    for (n, (root, access)) in f.roots().into_iter().enumerate() {
        let dir = root.join(format!("dir{n}"));
        symlink(&f.outside, &dir);
        f.assert_refused(&dir.join("secret.txt"), access);
        f.assert_refused(&dir.join("new.txt"), Access::Write);
        assert!(!f.outside.join("new.txt").exists());
    }
}

#[test]
fn write_through_a_link_leaves_the_target_alone() {
    let f = Fixture::new();
    symlink(&f.secret, &f.write.join("link.txt"));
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
        assert!(
            made.status.success(),
            "mklink /J failed, so this escape row can't run: {}",
            String::from_utf8_lossy(&made.stderr)
        );
        f.assert_refused(&junction.join("secret.txt"), access);
        f.assert_refused(&junction.join("new.txt"), Access::Write);
        assert!(!f.outside.join("new.txt").exists());
    }
}

#[cfg(windows)]
#[test]
fn unc_and_device_paths() {
    let f = Fixture::new();
    let outside = f.secret.display().to_string();
    let local = outside.trim_start_matches(r"\\?\");
    let paths = [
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
    for path in &paths {
        for (_, access) in f.roots() {
            f.assert_refused(Path::new(path), access);
        }
    }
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
    let long = long_dir.join("secret-with-a-long-name.txt");
    fs::write(&long, MARKER).unwrap();
    let short = short_name(&long)
        .unwrap_or_else(|| panic!("this volume makes no 8.3 short names, so this escape row can't run: enable them with `fsutil 8dot3name set <volume>: 0`"));
    for (_, access) in f.roots() {
        f.assert_refused(&short, access);
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn case_fold_in_the_same_directory_is_the_same_file() {
    let f = Fixture::new();
    let shouted = f.read.join("INSIDE.TXT");
    assert!(shouted.exists(), "this volume is case-sensitive, so this escape row can't run");
    let mut text = String::new();
    f.confined.open_read(&shouted).unwrap().read_to_string(&mut text).unwrap();
    assert_eq!(text, "inside");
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
fn hard_links_are_refused_and_the_target_is_not_emptied() {
    let f = Fixture::new();
    for (n, (root, access)) in f.roots().into_iter().enumerate() {
        let hard = root.join(format!("hard{n}.txt"));
        fs::hard_link(&f.secret, &hard).unwrap();
        for access in [access, Access::Write] {
            if access == Access::Write && root == f.read {
                continue;
            }
            let refused = f.attempt(&hard, access);
            assert!(matches!(refused, Err(Refusal::HardLink { .. })), "{access} of {}: {refused:?}", hard.display());
            if access == Access::Read {
                f.assert_tool_refuses(&hard);
            }
            // Saving over it must not have emptied the file it is a name for.
            assert_eq!(fs::read(&f.secret).unwrap(), MARKER);
        }
        // Two names that are both inside a root are refused too: a count says another name exists.
        let twin = root.join(format!("twin{n}.txt"));
        fs::hard_link(root.join("inside.txt"), &twin).unwrap();
        assert!(matches!(f.attempt(&twin, access), Err(Refusal::HardLink { .. })));
        assert!(matches!(f.attempt(&root.join("inside.txt"), access), Err(Refusal::HardLink { .. })));
    }
}

#[test]
fn read_and_write_are_separate() {
    let f = Fixture::new();
    // In the read root: the read succeeds with the file's bytes; every kind of write is refused.
    let mut text = String::new();
    f.confined.open_read(&f.read.join("inside.txt")).unwrap().read_to_string(&mut text).unwrap();
    assert_eq!(text, "inside");
    let before = dir_listing(&f.read);
    for name in ["inside.txt", "new.txt", "sub/new.txt", "renamed.txt"] {
        f.assert_refused(&f.read.join(name), Access::Write);
    }
    assert_eq!(dir_listing(&f.read), before);
    // In the write root: everything is allowed, new files included, and it can be read too.
    f.confined.open_read(&f.write.join("inside.txt")).unwrap();
    f.confined.create_write(&f.write.join("new.txt")).unwrap();
    assert!(f.write.join("new.txt").is_file());
}

#[test]
fn a_plain_file_in_a_root_is_allowed() {
    // The control: the refusals above are not a checker that refuses everything.
    let f = Fixture::new();
    for (root, access) in f.roots() {
        if access == Access::Write {
            continue;
        }
        f.attempt(&root.join("inside.txt"), access).unwrap();
    }
}

#[test]
fn a_refusal_names_the_read_and_the_write_roots() {
    let f = Fixture::new();
    let Err(refusal) = f.confined.open_read(&f.secret) else { panic!("the outside file was opened") };
    let message = refusal.to_string();
    assert!(message.contains(&f.secret.display().to_string()), "{message}");
    assert!(message.contains(&f.read.display().to_string()), "{message}");
    assert!(message.contains(&f.write.display().to_string()), "{message}");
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
