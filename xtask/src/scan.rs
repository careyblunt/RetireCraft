//! What the design scans share (docs/07 C7): reading a file as Rust tokens, walking them past test-only code, printing
//! a finding, and the reviewed allow-list with a count per entry.
//!
//! The walk skips the item, field or match arm under an outer `#[cfg(test)]`, and the rest of the file or module after
//! an inner `#![cfg(test)]`. An out-of-line test module (`#[cfg(test)] mod tests;` with its own file) is scanned in
//! full. Comments are not tokens, so they are never seen.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};

/// The directories scanned, relative to the repository root.
pub const SCANNED: &[&str] = &["crates/ui-egui/src", "crates/charts/src"];

/// The words after which a type name and a brace are a declaration, not a struct literal; so is `->` (a return type
/// before a function body).
const DECLARATION_WORDS: &[&str] = &["struct", "enum", "union", "impl", "for", "trait"];

/// The words that start an item, after which a `,` belongs to the item (generics, a tuple field) and does not end it.
const ITEM_WORDS: &[&str] = &[
    "fn",
    "mod",
    "struct",
    "enum",
    "union",
    "impl",
    "trait",
    "const",
    "static",
    "type",
    "use",
    "extern",
    "macro_rules",
];

/// A reviewed exception: the end of a file's path, the flagged expression as the scan prints it, how many copies of it
/// the file holds, and why it stays.
pub type Allowed = (&'static str, &'static str, usize, &'static str);

/// A flagged literal: the line it starts on and the expression as printed.
#[derive(Debug, PartialEq)]
pub struct Finding {
    pub line: usize,
    pub text: String,
}

/// The tokens printed without the lexer's spacing: groups with their arguments separated by `, `, and a space only
/// where two words would otherwise run together (`8 as f32`, `} else {`).
pub fn print(tokens: &[TokenTree]) -> String {
    let mut out = String::new();
    let mut after_joint_colon = false;
    let mut after_word = false;
    for token in tokens {
        let colon = matches!(token, TokenTree::Punct(p) if p.as_char() == ':');
        let joint = matches!(token, TokenTree::Punct(p) if p.spacing() == Spacing::Joint);
        let word = matches!(token, TokenTree::Ident(_) | TokenTree::Literal(_));
        if word && after_word {
            out.push(' ');
        }
        after_word = word || matches!(token, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace);
        match token {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::Brace => (" { ", " }"),
                    Delimiter::None => ("", ""),
                };
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                let args: Vec<String> = split_args(&inner).iter().map(|arg| print(arg)).collect();
                out.push_str(open);
                out.push_str(&args.join(", "));
                out.push_str(close);
            }
            // A field's `:`, not the second half of a path's `::`.
            TokenTree::Punct(p) if colon && !joint && !after_joint_colon && p.spacing() == Spacing::Alone => {
                out.push_str(": ");
            }
            other => out.push_str(&other.to_string()),
        }
        after_joint_colon = colon && joint;
    }
    out
}

/// The arguments of a group: its tokens split at top-level commas.
pub fn split_args(tokens: &[TokenTree]) -> Vec<&[TokenTree]> {
    tokens.split(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ',')).filter(|arg| !arg.is_empty()).collect()
}

/// The elements of a bracketed array argument, if the argument is one.
pub fn array_elements(arg: &[TokenTree]) -> Option<Vec<TokenTree>> {
    match arg {
        [TokenTree::Group(g)] if g.delimiter() == Delimiter::Bracket => Some(g.stream().into_iter().collect()),
        _ => None,
    }
}

/// Whether an argument is the literal zero, or an array of zeros.
pub fn is_zero(arg: &[TokenTree]) -> bool {
    match arg {
        [TokenTree::Literal(l)] => {
            let text = l.to_string().replace('_', "");
            if let Some(hex) = text.strip_prefix("0x") {
                let digits: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
                u64::from_str_radix(&digits, 16).is_ok_and(|v| v == 0)
            } else {
                let number: String = text.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                number.parse::<f64>().is_ok_and(|v| v == 0.0)
            }
        }
        _ => array_elements(arg).is_some_and(|inner| split_args(&inner).iter().all(|arg| is_zero(arg))),
    }
}

/// Whether the tokens from `i` are `::` followed by an identifier; returns that identifier's index.
pub fn path_step(tokens: &[TokenTree], i: usize) -> Option<usize> {
    match (tokens.get(i), tokens.get(i + 1), tokens.get(i + 2)) {
        (Some(TokenTree::Punct(a)), Some(TokenTree::Punct(b)), Some(TokenTree::Ident(_)))
            if a.as_char() == ':' && a.spacing() == Spacing::Joint && b.as_char() == ':' =>
        {
            Some(i + 2)
        }
        _ => None,
    }
}

/// The group with delimiter `delimiter` at `i`, as its tokens.
pub fn group_at(tokens: &[TokenTree], i: usize, delimiter: Delimiter) -> Option<Vec<TokenTree>> {
    match tokens.get(i) {
        Some(TokenTree::Group(g)) if g.delimiter() == delimiter => Some(g.stream().into_iter().collect()),
        _ => None,
    }
}

/// A `#[cfg(test)]` at some index: outer, on the next item, field or arm; or inner, on the rest of the enclosing
/// file or module.
enum TestAttribute {
    Outer(usize),
    Inner,
}

/// Whether the tokens at `i` are `#[cfg(test)]` (returning the index after it) or `#![cfg(test)]`.
fn test_attribute(tokens: &[TokenTree], i: usize) -> Option<TestAttribute> {
    let TokenTree::Punct(hash) = tokens.get(i)? else { return None };
    if hash.as_char() != '#' {
        return None;
    }
    let inner = matches!(tokens.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '!');
    let j = if inner { i + 2 } else { i + 1 };
    let body = group_at(tokens, j, Delimiter::Bracket)?;
    let text: String = body.iter().map(ToString::to_string).collect::<String>().split_whitespace().collect();
    if text != "cfg(test)" {
        return None;
    }
    Some(if inner { TestAttribute::Inner } else { TestAttribute::Outer(j + 1) })
}

/// The index after what an outer `#[cfg(test)]` covers, from `start`: up to an item's body or its `;`, or up to the
/// `,` that ends a field or a match arm. When what follows the attribute starts with an item word, a `,` belongs to the
/// item (`fn p<A, B>`) and does not end it; an item word later on (`&'static str`, `fn()`) does not count.
fn end_of_test_item(tokens: &[TokenTree], start: usize) -> usize {
    let item = starts_item(tokens, start);
    let mut j = start;
    while let Some(t) = tokens.get(j) {
        j += 1;
        match t {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => break,
            TokenTree::Punct(p) if p.as_char() == ';' => break,
            TokenTree::Punct(p) if p.as_char() == ',' && !item => break,
            _ => {}
        }
    }
    j
}

/// Whether the tokens from `start` begin an item: an item word first, after any further attributes and a leading
/// `pub` or `pub(..)`, `unsafe`, `async` or `extern "…"`.
fn starts_item(tokens: &[TokenTree], start: usize) -> bool {
    let mut j = start;
    loop {
        match tokens.get(j) {
            Some(TokenTree::Punct(p)) if p.as_char() == '#' => j += 2,
            Some(TokenTree::Ident(word)) => {
                let word = word.to_string();
                if ITEM_WORDS.contains(&word.as_str()) {
                    return true;
                }
                match word.as_str() {
                    "pub" if group_at(tokens, j + 1, Delimiter::Parenthesis).is_some() => j += 2,
                    "extern" if matches!(tokens.get(j + 1), Some(TokenTree::Literal(_))) => j += 2,
                    "pub" | "unsafe" | "async" => j += 1,
                    _ => return false,
                }
            }
            _ => return false,
        }
    }
}

/// Whether the token before `i` makes a type name and a brace a declaration: a declaration word, or the `->` of a
/// return type before a function body. A match arm's `=>` is not one.
pub fn declared(tokens: &[TokenTree], i: usize) -> bool {
    let before = |k: usize| i.checked_sub(k).and_then(|p| tokens.get(p));
    match before(1) {
        Some(TokenTree::Ident(word)) => DECLARATION_WORDS.contains(&word.to_string().as_str()),
        Some(TokenTree::Punct(gt)) if gt.as_char() == '>' => {
            matches!(before(2), Some(TokenTree::Punct(dash)) if dash.as_char() == '-' && dash.spacing() == Spacing::Joint)
        }
        _ => false,
    }
}

/// Calls `visit` at every token of `tokens` and of every group inside them, except test-only code. `visit` returns
/// the index to go on from when it has read past the token (a whole call, say), so what it read is not visited again;
/// `None` goes on to the next token, and into it when it is a group.
pub fn walk(tokens: &[TokenTree], visit: &mut dyn FnMut(&[TokenTree], usize) -> Option<usize>) {
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        match test_attribute(tokens, i) {
            Some(TestAttribute::Inner) => return,
            Some(TestAttribute::Outer(after)) => {
                i = end_of_test_item(tokens, after);
                continue;
            }
            None => {}
        }
        if let Some(next) = visit(tokens, i) {
            i = next.max(i + 1);
            continue;
        }
        if let TokenTree::Group(group) = token {
            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
            walk(&inner, visit);
        }
        i += 1;
    }
}

/// A file's tokens, or why it could not be read as Rust tokens.
pub fn tokens(src: &str) -> Result<Vec<TokenTree>, String> {
    Ok(TokenStream::from_str(src).map_err(|e| e.to_string())?.into_iter().collect())
}

/// One scan: what it is called, how it reads one file's tokens, and what it tells someone it flagged.
pub struct Scan {
    /// The task's name, as `cargo xtask <name>`.
    pub name: &'static str,
    /// What it looks for, as in "scanning … for colour literals".
    pub what: &'static str,
    /// How one finding is described, as in "a colour literal".
    pub finding: &'static str,
    /// What to do about a finding.
    pub advice: &'static str,
    /// The reviewed exceptions.
    pub allowed: &'static [Allowed],
    /// The findings in one file's tokens.
    pub find: fn(&[TokenTree]) -> Vec<Finding>,
}

/// Flagged literals of one file, with the allow-list applied; `seen` counts the copies each entry matched.
pub fn check_with(
    find: fn(&[TokenTree]) -> Vec<Finding>,
    list: &[Allowed],
    seen: &mut [usize],
    path: &str,
    src: &str,
) -> Result<Vec<Finding>, String> {
    let mut out = Vec::new();
    for finding in find(&tokens(src)?) {
        match list.iter().position(|(suffix, text, _, _)| path.ends_with(suffix) && finding.text == *text) {
            Some(index) => {
                if let Some(slot) = seen.get_mut(index) {
                    *slot += 1;
                }
            }
            None => out.push(finding),
        }
    }
    Ok(out)
}

/// The allow-list entries whose count of copies differs from what was seen: a new copy, a removed one, or a stale entry.
pub fn allow_list_problems(list: &[Allowed], seen: &[usize]) -> Vec<String> {
    list.iter()
        .zip(seen)
        .filter(|((_, _, expected, _), seen)| *expected != **seen)
        .map(|((path, text, expected, _), seen)| {
            format!("the allow-list entry for {path} expects {expected} cop(ies) of `{text}` but the scan found {seen}")
        })
        .collect()
}

/// Every `.rs` file under `dir`.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Runs `scan` over [`SCANNED`] under `root`. True when nothing is flagged and every allow-list entry matches its
/// count. A scanned directory that is missing or holds no Rust file is a failure, so a moved crate cannot pass by
/// being skipped.
pub fn run(scan: &Scan, root: &Path) -> bool {
    let name = scan.name;
    println!("$ {name}: scanning {} for {}", SCANNED.join(" and "), scan.what);
    let mut seen = vec![0; scan.allowed.len()];
    let mut bad = 0;
    for dir in SCANNED {
        let mut files = Vec::new();
        if let Err(e) = collect(&root.join(dir), &mut files) {
            eprintln!("error: {name}: could not read {dir}/: {e}");
            return false;
        }
        if files.is_empty() {
            eprintln!("error: {name}: {dir}/ holds no Rust file");
            return false;
        }
        files.sort();
        for file in &files {
            let shown = file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/");
            let src = match std::fs::read_to_string(file) {
                Ok(src) => src,
                Err(e) => {
                    eprintln!("error: {name}: could not read {shown}: {e}");
                    return false;
                }
            };
            match check_with(scan.find, scan.allowed, &mut seen, &shown, &src) {
                Ok(findings) => {
                    for f in findings {
                        eprintln!("{shown}:{}: {}: `{}`", f.line, scan.finding, f.text);
                        bad += 1;
                    }
                }
                Err(e) => {
                    eprintln!("error: {name}: could not read {shown} as Rust: {e}");
                    bad += 1;
                }
            }
        }
    }
    for problem in allow_list_problems(scan.allowed, &seen) {
        eprintln!("error: {name}: {problem}");
        bad += 1;
    }
    if bad > 0 {
        eprintln!("error: {name}: {bad} problem(s); {}", scan.advice);
    }
    bad == 0
}
