//! The scan for colour literals in the screens and the charts (docs/07 C7; AGENTS.md rule 14).
//!
//! Colours come only from craft-theme tokens. In `crates/ui-egui/src` and `crates/charts/src` the scan flags:
//!
//! - an associated function of a colour type (`Color32`, `Rgba`, `Hsva`, `HsvaGamma`) called with a literal in a colour
//!   channel (the first three arguments, or the first when there are fewer): `Color32::from_rgb(200, 0, 0)`,
//!   `Color32::from_rgba_unmultiplied(0, 0, 0, a)`, `Color32::from_gray(128)`, `Color32::from_hex("#ff0000")`;
//! - `from_black_alpha` and `from_white_alpha`, whatever the alpha, since the colour itself is fixed;
//! - a named colour constant (`Color32::RED`, `Rgba::BLACK`), except `TRANSPARENT`;
//! - the tuple form of a colour type with literal channels (`Rgba([0, 0, 0, 255])`);
//! - a string literal that is a hex colour (`"#1f6feb"`).
//!
//! Allowed: values derived from a token, such as `Color32::from_rgba_unmultiplied(r, g, b, a)` on a token's channels or a
//! token faded with a literal alpha, and transparent, whether named (`TRANSPARENT`) or all zero (`Rgba([0, 0, 0, 0])`).
//! Comments and the contents of strings are not code, so they are never flagged. Anything else goes in [`ALLOWED`] with
//! its reason. The scan reads tokens, so it also looks inside macro calls; it stops at items under `#[cfg(test)]`.
//!
//! It does not follow names: a colour type imported under another name, or a channel held in a `const`, is not seen.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};

/// The directories scanned, relative to the repository root.
const SCANNED: &[&str] = &["crates/ui-egui/src", "crates/charts/src"];

/// The colour types of egui and craft-theme.
const COLOUR_TYPES: &[&str] = &["Color32", "Rgba", "Hsva", "HsvaGamma"];

/// A reviewed exception: the end of a file's path, the flagged expression as the scan prints it, and why it stays.
type Allowed = (&'static str, &'static str, &'static str);

/// The literals that stay. Adding one is a claim a reviewer can check.
const ALLOWED: &[Allowed] = &[(
    "crates/charts/src/fan.rs",
    "Rgba([0, 0, 0, 255])",
    "the fallback of `pick` and `readable` for an empty candidate list, which the chart styles never pass; every \
     candidate they pass is a token",
)];

/// A colour literal: the line it starts on and the expression as printed.
#[derive(Debug, PartialEq)]
struct Finding {
    line: usize,
    text: String,
}

/// Whether `name` is spelled like a constant.
fn is_constant(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && name.chars().any(|c| c.is_ascii_uppercase())
}

/// Whether `text` is a string literal holding a hex colour: `#` and 3, 4, 6 or 8 hex digits.
fn is_hex_colour(text: &str) -> bool {
    let Some(inner) = text.strip_prefix("\"#").and_then(|t| t.strip_suffix('"')) else {
        return false;
    };
    matches!(inner.len(), 3 | 4 | 6 | 8) && inner.chars().all(|c| c.is_ascii_hexdigit())
}

/// The tokens printed without the lexer's spacing: groups with their arguments separated by `, `.
fn print(tokens: &[TokenTree]) -> String {
    let mut out = String::new();
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::None => ("", ""),
                };
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                let args: Vec<String> = split_args(&inner).iter().map(|arg| print(arg)).collect();
                out.push_str(open);
                out.push_str(&args.join(", "));
                out.push_str(close);
            }
            other => out.push_str(&other.to_string()),
        }
    }
    out
}

/// The arguments of a group: its tokens split at top-level commas.
fn split_args(tokens: &[TokenTree]) -> Vec<&[TokenTree]> {
    tokens.split(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ',')).filter(|arg| !arg.is_empty()).collect()
}

/// Whether an argument is a literal: a literal, a negated literal, or a bracketed list of literals.
fn is_literal(arg: &[TokenTree]) -> bool {
    match arg {
        [TokenTree::Literal(_)] => true,
        [TokenTree::Punct(p), TokenTree::Literal(_)] => p.as_char() == '-',
        [TokenTree::Group(g)] if g.delimiter() == Delimiter::Bracket => {
            let inner: Vec<TokenTree> = g.stream().into_iter().collect();
            let args = split_args(&inner);
            !args.is_empty() && channels(&args).iter().any(|arg| is_literal(arg))
        }
        _ => false,
    }
}

/// Whether an argument is the literal zero.
fn is_zero(arg: &[TokenTree]) -> bool {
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
        [TokenTree::Group(g)] if g.delimiter() == Delimiter::Bracket => {
            let inner: Vec<TokenTree> = g.stream().into_iter().collect();
            split_args(&inner).iter().all(|arg| is_zero(arg))
        }
        _ => false,
    }
}

/// The arguments that carry the colour: the first three, or the first when there are fewer. The fourth is alpha.
fn channels<'a>(args: &'a [&'a [TokenTree]]) -> &'a [&'a [TokenTree]] {
    let n = if args.len() >= 3 { 3 } else { 1 };
    args.get(..n).unwrap_or(args)
}

/// Whether a call's arguments make a colour literal: a literal channel, unless every argument is zero (transparent).
fn literal_colour(args: &[&[TokenTree]]) -> bool {
    !args.is_empty() && channels(args).iter().any(|arg| is_literal(arg)) && !args.iter().all(|arg| is_zero(arg))
}

/// Whether the tokens from `i` are `::` followed by an identifier; returns that identifier's index.
fn path_step(tokens: &[TokenTree], i: usize) -> Option<usize> {
    match (tokens.get(i), tokens.get(i + 1), tokens.get(i + 2)) {
        (Some(TokenTree::Punct(a)), Some(TokenTree::Punct(b)), Some(TokenTree::Ident(_)))
            if a.as_char() == ':' && a.spacing() == Spacing::Joint && b.as_char() == ':' =>
        {
            Some(i + 2)
        }
        _ => None,
    }
}

/// The parenthesised group at `i`, as its arguments.
fn call_args(tokens: &[TokenTree], i: usize) -> Option<Vec<TokenTree>> {
    match tokens.get(i) {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => Some(g.stream().into_iter().collect()),
        _ => None,
    }
}

/// Whether the tokens at `i` are an outer `#[cfg(test)]`, or an inner `#![cfg(test)]`; returns the index after it.
fn test_attribute(tokens: &[TokenTree], i: usize) -> Option<usize> {
    let TokenTree::Punct(hash) = tokens.get(i)? else { return None };
    if hash.as_char() != '#' {
        return None;
    }
    let mut j = i + 1;
    if matches!(tokens.get(j), Some(TokenTree::Punct(p)) if p.as_char() == '!') {
        j += 1;
    }
    match tokens.get(j)? {
        TokenTree::Group(g) if g.delimiter() == Delimiter::Bracket => {
            let text: String = g.stream().to_string().chars().filter(|c| !c.is_whitespace()).collect();
            (text == "cfg(test)").then_some(j + 1)
        }
        _ => None,
    }
}

/// The colour literals in one sequence of tokens and in every group inside it.
fn scan_tokens(tokens: &[TokenTree], found: &mut Vec<Finding>) {
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        if let Some(after) = test_attribute(tokens, i) {
            // Skip the item the attribute is on: up to its body or its `;`. An inner attribute covers the rest.
            let mut j = after;
            while let Some(t) = tokens.get(j) {
                j += 1;
                match t {
                    TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => break,
                    TokenTree::Punct(p) if p.as_char() == ';' => break,
                    _ => {}
                }
            }
            i = j;
            continue;
        }
        let line = token.span().start().line;
        match token {
            TokenTree::Ident(ty) if COLOUR_TYPES.contains(&ty.to_string().as_str()) => {
                if let Some(name_at) = path_step(tokens, i + 1) {
                    let name = tokens.get(name_at).map(ToString::to_string).unwrap_or_default();
                    if is_constant(&name) {
                        if name != "TRANSPARENT" {
                            found.push(Finding { line, text: format!("{ty}::{name}") });
                        }
                    } else if let Some(inner) = call_args(tokens, name_at + 1) {
                        let args = split_args(&inner);
                        let fixed = name.contains("black") || name.contains("white");
                        if fixed || literal_colour(&args) {
                            let text = print(tokens.get(i..name_at + 2).unwrap_or_default());
                            found.push(Finding { line, text });
                            // Past the call, so a hex string in it is not reported twice.
                            i = name_at + 2;
                            continue;
                        }
                    }
                } else if let Some(inner) = call_args(tokens, i + 1) {
                    // The tuple form, `Rgba([r, g, b, a])`. A `struct Rgba(..)` declaration has no literal channel.
                    let args = split_args(&inner);
                    if literal_colour(&args) {
                        found.push(Finding { line, text: print(tokens.get(i..i + 2).unwrap_or_default()) });
                    }
                }
            }
            TokenTree::Literal(lit) => {
                let text = lit.to_string();
                if is_hex_colour(&text) {
                    found.push(Finding { line, text });
                }
            }
            TokenTree::Group(group) => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                scan_tokens(&inner, found);
            }
            _ => {}
        }
        i += 1;
    }
}

/// The colour literals of one file, or why it could not be read as Rust tokens.
fn scan(src: &str) -> Result<Vec<Finding>, String> {
    let stream = TokenStream::from_str(src).map_err(|e| e.to_string())?;
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let mut found = Vec::new();
    scan_tokens(&tokens, &mut found);
    Ok(found)
}

/// Flagged literals of one file, with the allow-list applied; `used` records the entries that matched.
fn check_with(list: &[Allowed], used: &mut [bool], path: &str, src: &str) -> Result<Vec<Finding>, String> {
    let mut out = Vec::new();
    for finding in scan(src)? {
        match list.iter().position(|(suffix, text, _why)| path.ends_with(suffix) && finding.text == *text) {
            Some(index) => {
                if let Some(slot) = used.get_mut(index) {
                    *slot = true;
                }
            }
            None => out.push(finding),
        }
    }
    Ok(out)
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

/// Runs the check over [`SCANNED`] under `root`. True when nothing is flagged and no allow-list entry is stale. A
/// scanned directory that is missing or holds no Rust file is a failure, so a moved crate cannot pass by being skipped.
pub fn run(root: &Path) -> bool {
    println!("$ colours: scanning {} for colour literals", SCANNED.join(" and "));
    let mut used = vec![false; ALLOWED.len()];
    let mut bad = 0;
    for dir in SCANNED {
        let mut files = Vec::new();
        if let Err(e) = collect(&root.join(dir), &mut files) {
            eprintln!("error: colours: could not read {dir}/: {e}");
            return false;
        }
        if files.is_empty() {
            eprintln!("error: colours: {dir}/ holds no Rust file");
            return false;
        }
        files.sort();
        for file in &files {
            let shown = file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/");
            let src = match std::fs::read_to_string(file) {
                Ok(src) => src,
                Err(e) => {
                    eprintln!("error: colours: could not read {shown}: {e}");
                    return false;
                }
            };
            match check_with(ALLOWED, &mut used, &shown, &src) {
                Ok(findings) => {
                    for f in findings {
                        eprintln!("{shown}:{}: a colour literal: `{}`", f.line, f.text);
                        bad += 1;
                    }
                }
                Err(e) => {
                    eprintln!("error: colours: could not read {shown} as Rust: {e}");
                    bad += 1;
                }
            }
        }
    }
    for ((path, text, _why), _) in ALLOWED.iter().zip(&used).filter(|(_, used)| !**used) {
        eprintln!("error: colours: the allow-list entry for {path} matches nothing: `{text}`");
        bad += 1;
    }
    if bad > 0 {
        eprintln!(
            "error: colours: {bad} problem(s); take the colour from a craft-theme token, or allow-list it with a reason \
             in xtask/src/colours.rs"
        );
    }
    bad == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(src: &str) -> Vec<String> {
        check_with(&[], &mut [], "x.rs", src).unwrap_or_default().into_iter().map(|f| f.text).collect()
    }

    #[test]
    fn every_form_of_colour_literal_is_flagged() {
        let src = "fn paint(c: Ctx) {
    let a = Color32::from_rgb(200, 10, 10);
    let b = egui::Color32::from_rgba_unmultiplied(0, 0, 0, 128);
    let c = Color32::from_gray(128);
    let d = Color32::RED;
    let e = egui::Rgba::BLACK;
    let f = Rgba([12, 34, 56, 255]);
    let g = Color32::from_hex(\"#ff0000\");
    let h = \"#1F6FEB\";
    let i = Color32::from_black_alpha(alpha);
    let j = vec![Color32::from_rgb(1, 2, 3)];
    let k = Rgba::rgb(0x10, g, 0);
}
";
        assert_eq!(
            texts(src),
            [
                "Color32::from_rgb(200, 10, 10)",
                "Color32::from_rgba_unmultiplied(0, 0, 0, 128)",
                "Color32::from_gray(128)",
                "Color32::RED",
                "Rgba::BLACK",
                "Rgba([12, 34, 56, 255])",
                "Color32::from_hex(\"#ff0000\")",
                "\"#1F6FEB\"",
                "Color32::from_black_alpha(alpha)",
                "Color32::from_rgb(1, 2, 3)",
                "Rgba::rgb(0x10, g, 0)",
            ]
        );
    }

    #[test]
    fn token_derived_and_transparent_colours_pass() {
        let src = "pub struct Rgba(pub [u8; 4]);
fn color(rgba: Rgba) -> Color32 {
    let [r, g, b, a] = rgba.0;
    let faded = Color32::from_rgba_unmultiplied(r, g, b, 40);
    let none = [Color32::TRANSPARENT, Rgba([0, 0, 0, 0]), Color32::from_rgba_premultiplied(0, 0, 0, 0)];
    let back = Rgba::from(color(rgba));
    let same = Rgba([r, g, b, a]);
    let pick = list.get(0).copied().unwrap_or(Color32::TRANSPARENT);
    let id = \"#1\";
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
";
        assert!(texts(src).is_empty(), "{:?}", texts(src));
    }

    #[test]
    fn comments_strings_and_test_items_are_not_flagged_but_code_after_them_is() {
        let src = "// Color32::RED
/* Color32::from_rgb(1, 2, 3) */
/// `Color32::BLUE` is not used here.
fn f() { let s = \"Color32::RED is #fff\"; }
#[cfg(test)]
mod tests {
    fn t() { let c = Color32::WHITE; }
}
#[cfg(test)]
const PLANTED: Color32 = Color32::GREEN;
fn g() { let c = Color32::from_gray(9); }
";
        let found = check_with(&[], &mut [], "x.rs", src).unwrap_or_default();
        assert_eq!(found, [Finding { line: 11, text: "Color32::from_gray(9)".to_owned() }]);
    }

    #[test]
    fn an_allow_listed_literal_passes_and_is_recorded() {
        let list: &[Allowed] = &[("fan.rs", "Rgba([0, 0, 0, 255])", "fallback"), ("gone.rs", "Color32::RED", "stale")];
        let src = "let s = Rgba([0, 0, 0, 255]);\n";
        let mut used = [false; 2];
        assert!(check_with(list, &mut used, "crates/charts/src/fan.rs", src).unwrap_or_default().is_empty());
        assert_eq!(used, [true, false]);
        assert_eq!(check_with(list, &mut used, "crates/charts/src/style.rs", src).unwrap_or_default().len(), 1);
    }

    #[test]
    fn a_file_that_does_not_lex_is_an_error() {
        assert!(check_with(&[], &mut [], "x.rs", "fn f() { (").is_err());
    }
}
