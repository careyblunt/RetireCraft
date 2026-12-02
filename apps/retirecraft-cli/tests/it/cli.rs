//! RFC-0018 §2.7: the interface, pinned through `run`.

use std::ffi::OsString;

use clap_complete::Shell;
use craft_testkit::temp::TempDir;

use crate::support::{args, run};

#[test]
fn help_and_version_print_on_stdout_and_succeed() {
    for words in
        [&["--help"][..], &["-h"], &["--version"], &["-V"], &["mcp", "--help"], &["help", "mcp"], &["mcp", "--version"]]
    {
        let outcome = run(&args(words), b"");
        assert_eq!(outcome.code, 0, "{words:?}");
        assert!(!outcome.out.is_empty(), "{words:?}");
        assert!(outcome.err.is_empty(), "{words:?}: {}", outcome.err);
    }
}

#[test]
fn usage_errors_exit_2_with_the_message_on_stderr_only() {
    let cases: [&[&str]; 6] = [
        &[],
        // Both roots are required: a missing one is a usage error, before any work.
        &["mcp"],
        &["--no-such-flag"],
        &["no-such-command"],
        &["mcp", "--no-such-flag"],
        // A value flag never takes the next flag as its value.
        &["mcp", "--automation-read-root", "--automation-write-root", "x"],
    ];
    for words in cases {
        let outcome = run(&args(words), b"");
        assert_eq!(outcome.code, 2, "{words:?}");
        assert!(outcome.out.is_empty(), "{words:?}");
        assert!(!outcome.err.is_empty(), "{words:?}");
    }
}

#[test]
fn json_is_refused_where_no_result_is_printed() {
    // `--json` belongs to `project`; before a subcommand, or on `mcp`, it is refused, with stdout empty.
    for words in [&["--json", "mcp"][..], &["mcp", "--json"]] {
        let outcome = run(&args(words), b"");
        assert_eq!(outcome.code, 2, "{words:?}");
        assert!(outcome.out.is_empty(), "{words:?}");
    }
}

#[test]
fn a_failed_command_exits_1_with_error_prefix_and_empty_stdout() {
    let missing = TempDir::new("missing").unwrap().path().join("no-such-folder");
    let mut words = args(&["mcp", "--automation-read-root"]);
    words.push(missing.clone().into());
    words.push("--automation-write-root".into());
    words.push(missing.into());
    let outcome = run(&words, b"");
    assert_eq!(outcome.code, 1);
    assert!(outcome.out.is_empty());
    assert!(outcome.err.starts_with("error: "), "{}", outcome.err);
    assert_eq!(outcome.err.lines().count(), 1);
}

#[test]
fn a_repeatable_flag_is_accepted_repeated() {
    let (a, b, w) = (TempDir::new("a").unwrap(), TempDir::new("b").unwrap(), TempDir::new("w").unwrap());
    let mut words: Vec<OsString> = args(&["mcp"]);
    for dir in [a.path(), b.path()] {
        words.push("--automation-read-root".into());
        words.push(dir.into());
    }
    words.push("--automation-write-root".into());
    words.push(w.path().into());
    let outcome = run(&words, b"");
    assert_eq!(outcome.code, 0, "{}", outcome.err);
}

#[cfg(any(unix, windows))]
#[test]
fn a_path_that_is_not_unicode_reaches_the_command() {
    #[cfg(unix)]
    let bad: OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![b'x', 0xff, b'y']);
    #[cfg(windows)]
    let bad: OsString = std::os::windows::ffi::OsStringExt::from_wide(&[u16::from(b'x'), 0xD800, u16::from(b'y')]);
    let ok = TempDir::new("w").unwrap();
    let mut words = args(&["mcp", "--automation-write-root"]);
    words.push(ok.path().into());
    words.push("--automation-read-root".into());
    words.push(bad);
    let outcome = run(&words, b"");
    // Parsed (not a usage error); then refused as a root that does not exist.
    assert_eq!(outcome.code, 1, "{}", outcome.err);
    assert!(outcome.err.starts_with("error: "));
}

#[test]
fn completions_cover_every_shell_and_man_pages_every_command() {
    let mut cmd = retirecraft_cli::command();
    for shell in [Shell::Bash, Shell::Zsh, Shell::Fish, Shell::Elvish, Shell::PowerShell] {
        let mut script = Vec::new();
        clap_complete::generate(shell, &mut cmd, "retirecraft-cli", &mut script);
        let text = String::from_utf8_lossy(&script);
        // The subcommand is in the script, so the script is made from this command.
        assert!(text.contains("mcp"), "{shell}");
    }
    let dir = TempDir::new("man").unwrap();
    clap_mangen::generate_to(retirecraft_cli::command(), dir.path()).unwrap();
    let root = retirecraft_cli::command();
    assert!(dir.path().join("retirecraft-cli.1").is_file());
    for sub in root.get_subcommands() {
        assert!(dir.path().join(format!("retirecraft-cli-{}.1", sub.get_name())).is_file(), "{}", sub.get_name());
    }
}
