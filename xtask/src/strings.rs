//! The `strings` check: string literals with stray spaces.
//!
//! A literal wrapped across source lines without a trailing `\` keeps the newline and the next line's
//! indentation, so user text (and its translation key, R14) gains a run of spaces mid-sentence. This
//! scans the non-test Rust code under `crates/` and `apps/` for a literal holding a newline followed by
//! indentation, or two spaces in a row. A `\` line continuation is correct and is not flagged.

use std::path::{Path, PathBuf};

/// One allow-list entry: a file's path suffix, the whole literal and why its spacing is meant.
type Allowed = (&'static str, &'static str, &'static str);

/// Literals where the spacing is meant. Each entry is the file's path suffix, the whole literal (matched
/// exactly, so an edit to it is reviewed again) and the reason. A real defect is fixed, never listed. An
/// entry that matches nothing fails the check, so stale entries do not linger.
const ALLOWED: &[Allowed] = &[
    ("apps/retirecraft-cli/src/table.rs", "Scenario:  {}", "the preview's labels are padded to one column"),
    (
        "apps/retirecraft-cli/src/table.rs",
        "Method:    Monte Carlo, {} simulated paths (seed {}); the table is the deterministic path",
        "the preview's labels are padded to one column",
    ),
    (
        "apps/retirecraft-cli/src/table.rs",
        "Method:    one deterministic path at the scenario's assumptions; no spread or probability",
        "the preview's labels are padded to one column",
    ),
    ("apps/retirecraft-cli/src/table.rs", "Amounts:   {} in {basis}", "the preview's labels are padded to one column"),
    ("apps/retirecraft-cli/src/table.rs", "  ", "the two-space gap between table columns"),
    ("apps/retirecraft-cli/src/lib.rs", "{:<width$}  {}", "deliberate two-space column gap in the CLI tools table"),
    ("apps/retirecraft/src/screenshot.rs", "  ", "two spaces of indent per level of the accessibility tree dump"),
];

/// Words that start an item; after one, a `,` belongs to the item (generics, `where`), not to a field.
const ITEM_WORDS: &[&str] = &[
    "fn",
    "mod",
    "impl",
    "struct",
    "enum",
    "trait",
    "const",
    "static",
    "use",
    "type",
    "union",
    "macro_rules",
    "extern",
];

/// One flagged literal.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub line: usize,
    pub excerpt: String,
    /// The whole literal, for the allow-list.
    pub text: String,
}

/// The character at `i`, or NUL past the end.
fn at(chars: &[char], i: usize) -> char {
    chars.get(i).copied().unwrap_or('\0')
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Scans Rust source and returns the flagged literals, outside `#[cfg(test)]` items.
pub fn scan(src: &str) -> Vec<Finding> {
    let chars: Vec<char> = src.chars().collect();
    let mut found = Vec::new();
    let mut line = 1usize;
    let mut i = 0usize;
    let mut depth = 0usize;
    // Parentheses and brackets, so the `;` of `[u8; 4]` does not end an item.
    let mut nest = 0usize;
    // `Some(d)`: inside a `#[cfg(test)]` item whose body opened at depth `d`.
    let mut skip_to: Option<usize> = None;
    // A `#[cfg(test)]` was seen and its item has not started its body yet; whether an item word came.
    let mut pending_test = false;
    let mut item_word = false;
    while i < chars.len() {
        let c = at(&chars, i);
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if at(&chars, i + 1) == '/' => {
                while i < chars.len() && at(&chars, i) != '\n' {
                    i += 1;
                }
            }
            '/' if at(&chars, i + 1) == '*' => {
                let mut level = 1;
                i += 2;
                while i < chars.len() && level > 0 {
                    if at(&chars, i) == '/' && at(&chars, i + 1) == '*' {
                        level += 1;
                        i += 2;
                    } else if at(&chars, i) == '*' && at(&chars, i + 1) == '/' {
                        level -= 1;
                        i += 2;
                    } else {
                        if at(&chars, i) == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
            }
            '#' if chars.iter().skip(i).take(12).collect::<String>() == "#[cfg(test)]" => {
                pending_test = skip_to.is_none();
                item_word = false;
                i += 12;
            }
            '{' => {
                if pending_test {
                    pending_test = false;
                    skip_to = Some(depth);
                }
                depth += 1;
                i += 1;
            }
            '}' => {
                // A `}` ends a variant or field with a block, so the attribute did not reach an item body.
                pending_test = false;
                depth = depth.saturating_sub(1);
                if skip_to == Some(depth) {
                    skip_to = None;
                }
                i += 1;
            }
            '(' | '[' => {
                nest += 1;
                i += 1;
            }
            ')' | ']' => {
                nest = nest.saturating_sub(1);
                i += 1;
            }
            ';' => {
                if nest == 0 {
                    pending_test = false;
                }
                i += 1;
            }
            ',' => {
                if nest == 0 && !item_word {
                    pending_test = false;
                }
                i += 1;
            }
            // A raw string: `r"`, `r#"`, `br"`, `cr#"`; the prefix must not end an identifier.
            'r' | 'b' | 'c' if is_raw_start(&chars, i) => {
                let mut j = i + usize::from(c != 'r') + 1;
                let mut hashes = 0;
                while at(&chars, j) == '#' {
                    hashes += 1;
                    j += 1;
                }
                j += 1; // the opening quote
                while j < chars.len() {
                    if at(&chars, j) == '"' && (1..=hashes).all(|k| at(&chars, j + k) == '#') {
                        j += 1 + hashes;
                        break;
                    }
                    if at(&chars, j) == '\n' {
                        line += 1;
                    }
                    j += 1;
                }
                i = j;
            }
            '"' => {
                let (end, new_line, hits) = string_literal(&chars, i, line);
                if skip_to.is_none() {
                    found.extend(hits);
                }
                line = new_line;
                i = end;
            }
            '\'' => {
                // A char literal (`'a'`, `'\n'`) or a lifetime (`'a`).
                if at(&chars, i + 1) == '\\' {
                    i += 2;
                    while i < chars.len() && at(&chars, i) != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if at(&chars, i + 2) == '\'' {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            c if pending_test && is_ident(c) => {
                let start = i;
                while is_ident(at(&chars, i)) {
                    i += 1;
                }
                let word: String = chars.iter().skip(start).take(i - start).collect();
                item_word |= ITEM_WORDS.contains(&word.as_str());
            }
            _ => i += 1,
        }
    }
    found
}

/// Whether the character at `i` begins a raw string (`r"`, `r#"`, `br"`, `cr"`) rather than ending an
/// identifier.
fn is_raw_start(chars: &[char], i: usize) -> bool {
    if i > 0 && is_ident(at(chars, i - 1)) {
        return false;
    }
    let mut j = i;
    if matches!(at(chars, j), 'b' | 'c') {
        j += 1;
    }
    if at(chars, j) != 'r' {
        return false;
    }
    j += 1;
    while at(chars, j) == '#' {
        j += 1;
    }
    at(chars, j) == '"'
}

/// Reads the literal opened by the quote at `start`. Returns the index after it, the line there and what
/// it flagged.
fn string_literal(chars: &[char], start: usize, first_line: usize) -> (usize, usize, Vec<Finding>) {
    let mut line = first_line;
    let mut i = start + 1;
    let mut hits = Vec::new();
    let mut text = String::new();
    let mut flagged_at: Option<usize> = None;
    while i < chars.len() && at(chars, i) != '"' {
        let c = at(chars, i);
        if c == '\\' {
            let next = at(chars, i + 1);
            if next == '\n' || next == '\r' {
                // A continuation: the line break and the next line's indentation are dropped.
                i += 1;
                while i < chars.len() && at(chars, i).is_whitespace() {
                    if at(chars, i) == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
                continue;
            }
            text.push('\\');
            text.push(next);
            i += 2;
            continue;
        }
        if c == '\n' {
            let next = at(chars, i + 1);
            if (next == ' ' || next == '\t') && flagged_at.is_none() {
                flagged_at = Some(line);
            }
            line += 1;
        } else if c == ' ' && at(chars, i + 1) == ' ' && flagged_at.is_none() {
            flagged_at = Some(line);
        }
        text.push(c);
        i += 1;
    }
    if let Some(at_line) = flagged_at {
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        hits.push(Finding { line: at_line, excerpt: flat.chars().take(60).collect(), text });
    }
    (i + 1, line, hits)
}

/// The index of the entry of `list` that excuses the literal `text` in the file at `path`.
fn allowed(list: &[Allowed], path: &str, text: &str) -> Option<usize> {
    list.iter().position(|(suffix, literal, _why)| path.ends_with(suffix) && text == *literal)
}

/// Flagged literals of one file, with the allow-list applied; `used` records the entries that matched.
fn check_with(list: &[Allowed], used: &mut [bool], path: &str, src: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    for finding in scan(src) {
        match allowed(list, path, &finding.text) {
            Some(index) => {
                if let Some(slot) = used.get_mut(index) {
                    *slot = true;
                }
            }
            None => out.push(finding),
        }
    }
    out
}

/// Every `.rs` file under `dir`, except those in `tests`, `target` and `vendor` directories.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if path.is_dir() {
            if !matches!(name, "tests" | "target" | "vendor" | ".git") {
                collect(&path, out)?;
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Runs the check over `crates/` and `apps/` under `root`. True when nothing is flagged and no allow-list
/// entry is stale.
pub fn run(root: &Path) -> bool {
    println!("$ strings: scanning crates/ and apps/ for stray spaces in string literals");
    let mut files = Vec::new();
    for dir in ["crates", "apps"] {
        if let Err(e) = collect(&root.join(dir), &mut files) {
            eprintln!("error: strings: could not read {dir}/: {e}");
            return false;
        }
    }
    files.sort();
    let mut used = vec![false; ALLOWED.len()];
    let mut bad = 0;
    for file in &files {
        let shown = file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/");
        let src = match std::fs::read_to_string(file) {
            Ok(src) => src,
            Err(e) => {
                eprintln!("error: strings: could not read {shown}: {e}");
                return false;
            }
        };
        for f in check_with(ALLOWED, &mut used, &shown, &src) {
            eprintln!("{shown}:{}: stray spaces in a string literal: \"{}\"", f.line, f.excerpt);
            bad += 1;
        }
    }
    for ((path, literal, _why), _) in ALLOWED.iter().zip(&used).filter(|(_, used)| !**used) {
        eprintln!("error: strings: the allow-list entry for {path} matches nothing: \"{literal}\"");
        bad += 1;
    }
    if bad > 0 {
        eprintln!(
            "error: strings: {bad} problem(s); end a wrapped line with `\\`, or allow-list it in xtask/src/strings.rs"
        );
    }
    bad == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(src: &str) -> Vec<usize> {
        check_with(&[], &mut [], "x.rs", src).iter().map(|f| f.line).collect()
    }

    #[test]
    fn a_wrapped_literal_is_flagged_at_its_break() {
        assert_eq!(lines("fn f() {\n    let s = \"one\n        two\";\n}\n"), vec![2]);
    }

    #[test]
    fn a_backslash_continuation_is_not_flagged() {
        assert!(lines("let s = \"one \\\n        two\";\n").is_empty());
    }

    #[test]
    fn a_double_space_is_flagged() {
        assert_eq!(lines("let s = \"a  b\";\n"), vec![1]);
    }

    #[test]
    fn raw_strings_char_literals_comments_and_lifetimes_are_not_flagged() {
        let src = "// \"a  b\"\n/* \"c  d\" */\nlet r = r#\"e  f\"#;\nlet z = cr#\"g  h\"#;\nlet c = ' ';\nlet q = '\"';\nfn g<'a>(x: &'a str) -> &'a str { x }\nlet ok = \"fine\";\n";
        assert!(lines(src).is_empty());
    }

    #[test]
    fn code_after_a_raw_string_and_a_char_quote_is_still_scanned() {
        assert_eq!(lines("let a = r\"x\"; let b = '\"'; let c = \"p  q\";\n"), vec![1]);
    }

    #[test]
    fn test_modules_are_skipped_but_code_after_them_is_not() {
        let src = "#[cfg(test)]\nmod tests {\n    fn t() { let s = \"a  b\"; }\n}\nlet s = \"c  d\";\n";
        assert_eq!(lines(src), vec![5]);
    }

    #[test]
    fn a_test_attribute_on_a_match_arm_does_not_hide_the_next_arm() {
        let src = "match x {
    #[cfg(test)]
    A => 1,
    B => {
        let s = \"X  y\";
        2
    }
}
";
        assert_eq!(lines(src), vec![5]);
    }

    #[test]
    fn a_test_fn_with_an_array_type_and_generics_is_skipped_whole() {
        let src = "#[cfg(test)]\nfn p<A, B>(x: [u8; 4]) { let s = \"a  b\"; }\nfn q() { let s = \"c  d\"; }\n";
        assert_eq!(lines(src), vec![3]);
    }

    #[test]
    fn an_allow_listed_literal_passes_and_is_recorded() {
        let list: &[Allowed] = &[("table.rs", "a  b", "column padding"), ("gone.rs", "c  d", "stale")];
        let src = "let s = \"a  b\";\n";
        let mut used = [false; 2];
        assert!(check_with(list, &mut used, "crates/x/src/table.rs", src).is_empty());
        assert_eq!(used, [true, false]);
        assert_eq!(check_with(list, &mut used, "crates/x/src/other.rs", src).len(), 1);
    }
}
