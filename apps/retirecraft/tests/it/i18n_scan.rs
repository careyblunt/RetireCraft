//! The scan for user-facing text that skipped the translation system (docs/07 §12.2, R14; AGENTS.md rule 16).
//!
//! Every string literal in `src/` that holds a letter must stand inside a call of `tr`, `trf` or `trn`, inside a macro
//! that reads a build-time value (`env!`, `concat!`, `include!`), or be one of the names in [`NOT_TEXT`]: file names, option
//! names and the other words no person is meant to read as the app's own text. Code after `#[cfg(test)]` is not scanned,
//! so test modules go last in a file.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The literals that are not text for people. Adding one is a claim a reviewer can check.
const NOT_TEXT: &[&str] = &[
    // The app's name and its ids.
    "RetireCraft",
    "retirecraft",
    // The command line and the environment.
    "--screenshot",
    "RETIRECRAFT_LANG",
    "RETIRECRAFT_REGION",
    "RETIRECRAFT_THEME",
    "RETIRECRAFT_START_VIEW",
    // The values those variables and `config.toml` take.
    "start",
    "light",
    "dark",
    "system",
    "auto",
    // The keys of the shell's slots.
    "sidebar",
    // The file beside a screenshot, and the developer's dump of its accessibility tree.
    "a11y.txt",
    "selected",
    "disabled",
    "focused",
];

/// A string literal and where it stands.
struct Literal {
    text: String,
    line: usize,
    /// Inside a call of `tr`, `trf` or `trn`.
    translated: bool,
    /// Inside a macro that reads a build-time value.
    build_time: bool,
}

/// What an open parenthesis belongs to.
#[derive(Clone, Copy, Default)]
struct Paren {
    translated: bool,
    build_time: bool,
}

/// The string literals of a source file, up to its test module.
fn literals(source: &str) -> Vec<Literal> {
    let chars: Vec<char> = source.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let (mut found, mut parens, mut line, mut i) = (Vec::new(), Vec::<Paren>::new(), 1, 0);
    while i < chars.len() {
        let c = at(i);
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if at(i + 1) == '/' => {
                while i < chars.len() && at(i) != '\n' {
                    i += 1;
                }
            }
            '/' if at(i + 1) == '*' => {
                // Comments do not nest in the sources this scans.
                while i < chars.len() && !(at(i) == '*' && at(i + 1) == '/') {
                    line += usize::from(at(i) == '\n');
                    i += 1;
                }
                i += 2;
            }
            '#' if at(i + 1) == '[' || (at(i + 1) == '!' && at(i + 2) == '[') => {
                if source_from(&chars, i).starts_with("#[cfg(test)]") {
                    break;
                }
                // An attribute holds no text for people: skip to its closing bracket.
                let (mut depth, mut opened) = (0, false);
                while i < chars.len() {
                    match at(i) {
                        '[' => {
                            depth += 1;
                            opened = true;
                        }
                        ']' => depth -= 1,
                        '"' => {
                            i += 1;
                            while i < chars.len() && at(i) != '"' {
                                i += if at(i) == '\\' { 2 } else { 1 };
                            }
                        }
                        '\n' => line += 1,
                        _ => {}
                    }
                    i += 1;
                    if opened && depth == 0 {
                        break;
                    }
                }
            }
            '\'' => {
                // A character literal, or a lifetime.
                if at(i + 1) == '\\' {
                    i += 2;
                    while i < chars.len() && at(i) != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if at(i + 2) == '\'' {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            '"' | 'r' | 'b' if starts_string(&chars, i) => {
                let (text, end, lines) = read_string(&chars, i);
                let flags = parens.iter().fold(Paren::default(), |all, p| Paren {
                    translated: all.translated || p.translated,
                    build_time: all.build_time || p.build_time,
                });
                found.push(Literal { text, line, translated: flags.translated, build_time: flags.build_time });
                line += lines;
                i = end;
            }
            '(' => {
                let (name, start) = identifier_before(&chars, i);
                let method = start > 0 && chars.get(start - 1) == Some(&'.');
                parens.push(Paren {
                    translated: !method && matches!(name.as_str(), "tr" | "trf" | "trn"),
                    build_time: matches!(name.as_str(), "env" | "concat" | "include" | "include_str"),
                });
                i += 1;
            }
            ')' => {
                parens.pop();
                i += 1;
            }
            _ => i += 1,
        }
    }
    found
}

fn source_from(chars: &[char], i: usize) -> String {
    chars.iter().skip(i).take(16).collect()
}

/// The identifier that ends just before `i` (past the `!` of a macro call), and where it starts.
fn identifier_before(chars: &[char], i: usize) -> (String, usize) {
    let mut end = i;
    if end > 0 && chars.get(end - 1) == Some(&'!') {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && chars.get(start - 1).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
        start -= 1;
    }
    (chars.get(start..end).map(|name| name.iter().collect()).unwrap_or_default(), start)
}

/// Whether a string literal starts at `i`: `"`, `r"`, `r#"`, `b"`, and not an identifier that happens to start with r or b.
fn starts_string(chars: &[char], i: usize) -> bool {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    if i > 0 && chars.get(i - 1).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
        return false;
    }
    match at(i) {
        '"' => true,
        'b' => at(i + 1) == '"' || (at(i + 1) == 'r' && matches!(at(i + 2), '"' | '#')),
        'r' => at(i + 1) == '"' || (at(i + 1) == '#' && matches!(at(i + 2), '"' | '#')),
        _ => false,
    }
}

/// Reads the string literal at `i`: its text, the index after it and the lines it spans.
fn read_string(chars: &[char], mut i: usize) -> (String, usize, usize) {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut raw = false;
    while matches!(at(i), 'b' | 'r') {
        raw |= at(i) == 'r';
        i += 1;
    }
    let mut hashes = 0;
    while at(i) == '#' {
        hashes += 1;
        i += 1;
    }
    i += 1; // the opening quote
    let (mut text, mut lines) = (String::new(), 0);
    while i < chars.len() {
        let c = at(i);
        if c == '"' && (0..hashes).all(|h| at(i + 1 + h) == '#') {
            return (text, i + 1 + hashes, lines);
        }
        if c == '\\' && !raw {
            i += 1;
            match at(i) {
                'n' => text.push('\n'),
                '\n' => {
                    lines += 1;
                    while at(i + 1).is_whitespace() {
                        lines += usize::from(at(i + 1) == '\n');
                        i += 1;
                    }
                }
                other => text.push(other),
            }
        } else {
            lines += usize::from(c == '\n');
            text.push(c);
        }
        i += 1;
    }
    (text, i, lines)
}

/// The `.rs` files under `dir`.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Every literal of `src/`, with the file it is in.
fn source_literals() -> Vec<(PathBuf, Literal)> {
    let mut files = Vec::new();
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(!files.is_empty(), "the scan found no sources");
    files
        .into_iter()
        .flat_map(|file| {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            literals(&text).into_iter().map(|literal| (file.clone(), literal)).collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `text` has a letter outside its `{placeholders}`.
fn has_letters(text: &str) -> bool {
    let mut in_braces = false;
    text.chars().any(|c| match c {
        '{' => {
            in_braces = true;
            false
        }
        '}' => {
            in_braces = false;
            false
        }
        _ => !in_braces && c.is_alphabetic(),
    })
}

#[test]
fn no_user_facing_text_skips_the_translation_system() {
    let loose: Vec<String> = source_literals()
        .into_iter()
        .filter(|(_, l)| !l.translated && !l.build_time && has_letters(&l.text) && !NOT_TEXT.contains(&l.text.trim()))
        .map(|(file, l)| format!("{}:{}: {:?}", file.display(), l.line, l.text))
        .collect();
    assert!(loose.is_empty(), "text outside tr, trf and trn:\n{}", loose.join("\n"));
}

#[test]
fn the_scan_sees_text_that_skips_the_translation_system() {
    // The scan must find what it is there to find: a bare label, but not a translated one or an attribute's value.
    let sample = r#"
        #![cfg_attr(windows, windows_subsystem = "windows")]
        fn f() {
            Text::new("Bare label");
            Text::new(tr("Translated label"));
            let n = trn(1, "{n} item", "{n} items");
            let s = trf("Hello {name}", &[("name", &x)]);
            let v = env!("CARGO_PKG_VERSION");
            let c = 'x'; let l: &'static str = "";
            // "a comment"
        }
        #[cfg(test)]
        mod tests { fn t() { let _ = "after the tests"; } }
    "#;
    let found = literals(sample);
    let loose: Vec<&str> = found
        .iter()
        .filter(|l| !l.translated && !l.build_time && has_letters(&l.text))
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(loose, ["Bare label"]);
    assert!(found.iter().any(|l| l.translated && l.text == "{n} items"), "a plural key is found inside trn");
}

#[test]
fn the_names_that_are_not_text_are_all_used() {
    // A name that nothing uses any more is a hole a real label could hide in.
    let used: BTreeSet<String> = source_literals().into_iter().map(|(_, l)| l.text).collect();
    let unused: Vec<&&str> = NOT_TEXT.iter().filter(|name| !used.iter().any(|text| text.trim() == **name)).collect();
    assert!(unused.is_empty(), "listed in NOT_TEXT but not in the sources: {unused:?}");
}

/// The English keys of every `tr`, `trf` and `trn` call in the sources.
pub fn translated_keys() -> BTreeSet<String> {
    source_literals().into_iter().filter(|(_, l)| l.translated).map(|(_, l)| l.text).collect()
}
