//! The scan for colour literals in the screens and the charts (docs/07 C7; AGENTS.md rule 14).
//!
//! Colours come only from craft-theme tokens. In `crates/ui-egui/src` and `crates/charts/src` the scan flags:
//!
//! - an associated function of a colour type (egui's `Color32`, `Rgba`, `Hsva`, `HsvaGamma`; craft-theme's `Rgba`,
//!   `Srgba`, `Oklch`, `Oklab`, `Hsb`, `Lab`) called with a literal in a colour channel (the first three arguments, or
//!   the first when there are fewer): `Color32::from_rgb(200, 0, 0)`, `Color32::from_rgba_unmultiplied(0, 0, 0, a)`,
//!   `Color32::from_gray(128)`, `Color32::from_hex("#ff0000")`, `Srgba::rgb(0.2, 0.4, 0.6)`;
//! - `from_black_alpha` and `from_white_alpha`, whatever the alpha, since the colour itself is fixed;
//! - a named colour constant (`Color32::RED`, `Rgba::BLACK`), except `TRANSPARENT`;
//! - the tuple form of a colour type with literal channels (`Rgba([0, 0, 0, 255])`);
//! - the struct form of a colour type with a literal channel field (`Srgba { r: 1.0, g, b, a }`, `Oklch { l: 0.5, .. }`);
//! - a string literal, plain or raw, that is a hex colour (`"#1f6feb"`, `r"#fff"`).
//!
//! Allowed: values derived from a token, such as `Color32::from_rgba_unmultiplied(r, g, b, a)` on a token's channels or a
//! token faded with a literal alpha, and transparent: named (`TRANSPARENT`), or every value zero where an alpha is given
//! (four arguments, a four-element array such as `Rgba([0, 0, 0, 0])`, or an `a` field). An all-zero colour with no
//! alpha, such as `from_rgb(0, 0, 0)` or `from_gray(0)`, is opaque black and is flagged. Comments and the contents of
//! strings are not code, so they are never flagged. Anything else goes in [`ALLOWED`] with its reason and count. The
//! scan reads tokens, so it also looks inside macro calls. It skips the item, field or match arm under an outer
//! `#[cfg(test)]`, and the rest of the file or module after an inner `#![cfg(test)]`.
//!
//! Limits: it does not follow names, so a colour type imported under another name, or a channel held in a `const`, is
//! not seen. An out-of-line test module (`#[cfg(test)] mod tests;` with its own file) is scanned in full. Colour types
//! not named above are not checked.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};

/// The directories scanned, relative to the repository root.
const SCANNED: &[&str] = &["crates/ui-egui/src", "crates/charts/src"];

/// The colour types of egui and craft-theme.
const COLOUR_TYPES: &[&str] = &["Color32", "Rgba", "Hsva", "HsvaGamma", "Srgba", "Oklch", "Oklab", "Hsb", "Lab"];

/// The colour types whose struct form has an alpha field `a`. In `Lab` and `Oklab`, `a` is a colour axis.
const ALPHA_FIELD_TYPES: &[&str] = &["Hsva", "HsvaGamma", "Srgba"];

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
type Allowed = (&'static str, &'static str, usize, &'static str);

/// The literals that stay. Adding one is a claim a reviewer can check; a new copy, or a removed one, fails the scan.
const ALLOWED: &[Allowed] = &[(
    "crates/charts/src/fan.rs",
    "Rgba([0, 0, 0, 255])",
    2,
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

/// The contents of a plain or raw string literal (`"x"`, `r"x"`, `r#"x"#`).
fn string_contents(text: &str) -> Option<&str> {
    if let Some(raw) = text.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let fence = "#".repeat(hashes);
        raw.strip_prefix(fence.as_str())?.strip_suffix(fence.as_str())?.strip_prefix('"')?.strip_suffix('"')
    } else {
        text.strip_prefix('"')?.strip_suffix('"')
    }
}

/// Whether `text` is a string literal holding a hex colour: `#` and 3, 4, 6 or 8 hex digits.
fn is_hex_colour(text: &str) -> bool {
    let Some(inner) = string_contents(text).and_then(|t| t.strip_prefix('#')) else {
        return false;
    };
    matches!(inner.len(), 3 | 4 | 6 | 8) && inner.chars().all(|c| c.is_ascii_hexdigit())
}

/// The tokens printed without the lexer's spacing: groups with their arguments separated by `, `.
fn print(tokens: &[TokenTree]) -> String {
    let mut out = String::new();
    let mut after_joint_colon = false;
    for token in tokens {
        let colon = matches!(token, TokenTree::Punct(p) if p.as_char() == ':');
        let joint = matches!(token, TokenTree::Punct(p) if p.spacing() == Spacing::Joint);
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
fn split_args(tokens: &[TokenTree]) -> Vec<&[TokenTree]> {
    tokens.split(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ',')).filter(|arg| !arg.is_empty()).collect()
}

/// The elements of a bracketed array argument, if the argument is one.
fn array_elements(arg: &[TokenTree]) -> Option<Vec<TokenTree>> {
    match arg {
        [TokenTree::Group(g)] if g.delimiter() == Delimiter::Bracket => Some(g.stream().into_iter().collect()),
        _ => None,
    }
}

/// Whether an argument is a literal: a literal, a negated literal, or an array with a literal channel.
fn is_literal(arg: &[TokenTree]) -> bool {
    match arg {
        [TokenTree::Literal(_)] => true,
        [TokenTree::Punct(p), TokenTree::Literal(_)] => p.as_char() == '-',
        _ => array_elements(arg).is_some_and(|inner| {
            let args = split_args(&inner);
            !args.is_empty() && channels(&args).iter().any(|arg| is_literal(arg))
        }),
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
        _ => array_elements(arg).is_some_and(|inner| split_args(&inner).iter().all(|arg| is_zero(arg))),
    }
}

/// The arguments that carry the colour: the first three, or the first when there are fewer. The fourth is alpha.
fn channels<'a>(args: &'a [&'a [TokenTree]]) -> &'a [&'a [TokenTree]] {
    let n = if args.len() >= 3 { 3 } else { 1 };
    args.get(..n).unwrap_or(args)
}

/// Whether the arguments are transparent: four zeros, or one array of four zeros. Without an alpha, zero is black.
fn transparent(args: &[&[TokenTree]]) -> bool {
    match args {
        [one] => array_elements(one).is_some_and(|inner| split_args(&inner).len() == 4 && is_zero(one)),
        _ => args.len() == 4 && args.iter().all(|arg| is_zero(arg)),
    }
}

/// Whether a call's arguments make a colour literal: a literal channel, unless the colour is transparent.
fn literal_colour(args: &[&[TokenTree]]) -> bool {
    !args.is_empty() && channels(args).iter().any(|arg| is_literal(arg)) && !transparent(args)
}

/// Whether a struct literal's fields make a colour literal: a literal in a channel field, unless the type has an alpha
/// field, it is given, and every field is zero. A field without a value (`r,`) or a rest (`..c`) is not a literal.
fn literal_fields(ty: &str, inner: &[TokenTree]) -> bool {
    let has_alpha = ALPHA_FIELD_TYPES.contains(&ty);
    let mut fields = Vec::new();
    for field in split_args(inner) {
        if let [TokenTree::Ident(name), TokenTree::Punct(colon), value @ ..] = field
            && colon.as_char() == ':'
            && colon.spacing() == Spacing::Alone
        {
            fields.push((name.to_string(), value));
        }
    }
    let alpha_given = has_alpha && fields.iter().any(|(name, _)| name == "a");
    if alpha_given && !fields.is_empty() && fields.iter().all(|(_, value)| is_zero(value)) {
        return false;
    }
    fields.iter().any(|(name, value)| !(has_alpha && name == "a") && is_literal(value))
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

/// The group with delimiter `delimiter` at `i`, as its tokens.
fn group_at(tokens: &[TokenTree], i: usize, delimiter: Delimiter) -> Option<Vec<TokenTree>> {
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
fn declared(tokens: &[TokenTree], i: usize) -> bool {
    let before = |k: usize| i.checked_sub(k).and_then(|p| tokens.get(p));
    match before(1) {
        Some(TokenTree::Ident(word)) => DECLARATION_WORDS.contains(&word.to_string().as_str()),
        Some(TokenTree::Punct(gt)) if gt.as_char() == '>' => {
            matches!(before(2), Some(TokenTree::Punct(dash)) if dash.as_char() == '-' && dash.spacing() == Spacing::Joint)
        }
        _ => false,
    }
}

/// The colour literals in one sequence of tokens and in every group inside it.
fn scan_tokens(tokens: &[TokenTree], found: &mut Vec<Finding>) {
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
        let line = token.span().start().line;
        match token {
            TokenTree::Ident(ty) if COLOUR_TYPES.contains(&ty.to_string().as_str()) => {
                let ty = ty.to_string();
                let declared = declared(tokens, i);
                if let Some(name_at) = path_step(tokens, i + 1) {
                    let name = tokens.get(name_at).map(ToString::to_string).unwrap_or_default();
                    if is_constant(&name) {
                        if name != "TRANSPARENT" {
                            found.push(Finding { line, text: format!("{ty}::{name}") });
                        }
                    } else if let Some(inner) = group_at(tokens, name_at + 1, Delimiter::Parenthesis) {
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
                } else if let Some(inner) = group_at(tokens, i + 1, Delimiter::Parenthesis) {
                    // The tuple form, `Rgba([r, g, b, a])`. A `struct Rgba(..)` declaration has no literal channel.
                    if literal_colour(&split_args(&inner)) {
                        found.push(Finding { line, text: print(tokens.get(i..i + 2).unwrap_or_default()) });
                    }
                } else if let Some(inner) = group_at(tokens, i + 1, Delimiter::Brace)
                    && !declared
                    && literal_fields(&ty, &inner)
                {
                    // The struct form, `Srgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }`.
                    found.push(Finding { line, text: print(tokens.get(i..i + 2).unwrap_or_default()) });
                    i += 2;
                    continue;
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

/// Flagged literals of one file, with the allow-list applied; `seen` counts the copies each entry matched.
fn check_with(list: &[Allowed], seen: &mut [usize], path: &str, src: &str) -> Result<Vec<Finding>, String> {
    let mut out = Vec::new();
    for finding in scan(src)? {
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
fn allow_list_problems(list: &[Allowed], seen: &[usize]) -> Vec<String> {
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

/// Runs the check over [`SCANNED`] under `root`. True when nothing is flagged and every allow-list entry matches its
/// count. A scanned directory that is missing or holds no Rust file is a failure, so a moved crate cannot pass by
/// being skipped.
pub fn run(root: &Path) -> bool {
    println!("$ colours: scanning {} for colour literals", SCANNED.join(" and "));
    let mut seen = vec![0; ALLOWED.len()];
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
            match check_with(ALLOWED, &mut seen, &shown, &src) {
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
    for problem in allow_list_problems(ALLOWED, &seen) {
        eprintln!("error: colours: {problem}");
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
    let l = Color32::from_rgb(0, 0, 0);
    let m = Color32::from_gray(0);
    let n = egui::Rgba::from_rgb(0.0, 0.0, 0.0);
    let o = Srgba::new(0.2, 0.4, 0.6, 1.0);
    let p = Srgba { r: 1.0, g: x, b: x, a: 1.0 };
    let q = Oklch { l: 0.5, c: 0.1, h: 120.0 };
    let r = r\"#fff\";
    let s = r#\"#00ff00\"#;
    let t = match k {
        0 => Srgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 },
        1 => Oklch { l: 0.6, c: 0.1, h: 200.0 }.to_srgba(),
        _ => Lab { l: 50.0, a: x, b: y }.into(),
    };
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
                "Color32::from_rgb(0, 0, 0)",
                "Color32::from_gray(0)",
                "Rgba::from_rgb(0.0, 0.0, 0.0)",
                "Srgba::new(0.2, 0.4, 0.6, 1.0)",
                "Srgba { r: 1.0, g: x, b: x, a: 1.0 }",
                "Oklch { l: 0.5, c: 0.1, h: 120.0 }",
                "r\"#fff\"",
                "r#\"#00ff00\"#",
                "Srgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }",
                "Oklch { l: 0.6, c: 0.1, h: 200.0 }",
                "Lab { l: 50.0, a: x, b: y }",
            ]
        );
    }

    #[test]
    fn token_derived_and_transparent_colours_pass() {
        let src = "pub struct Rgba(pub [u8; 4]);
pub struct Srgba { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }
impl Srgba { pub const fn rgb(r: f32, g: f32, b: f32) -> Srgba { Srgba { r, g, b, a: 1.0 } } }
fn color(rgba: Rgba) -> Color32 {
    let [r, g, b, a] = rgba.0;
    let faded = Color32::from_rgba_unmultiplied(r, g, b, 40);
    let none = [Color32::TRANSPARENT, Rgba([0, 0, 0, 0]), Color32::from_rgba_premultiplied(0, 0, 0, 0)];
    let clear = Srgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    let moved = Srgba { a: 0.5, ..token };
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
#[cfg(test)]
fn p<A, B>(x: A) -> Color32 { Color32::BLUE }
fn g() { let c = Color32::from_gray(9); }
";
        let found = check_with(&[], &mut [], "x.rs", src).unwrap_or_default();
        assert_eq!(found, [Finding { line: 13, text: "Color32::from_gray(9)".to_owned() }]);
    }

    #[test]
    fn a_test_attribute_on_a_match_arm_does_not_hide_the_next_arm() {
        let src = "fn f(k: u8) -> Color32 {
    match k {
        #[cfg(test)]
        0 => Color32::TRANSPARENT,
        1 => Color32::RED,
        _ => Color32::from_rgb(10, 20, 30),
    }
}
";
        assert_eq!(texts(src), ["Color32::RED", "Color32::from_rgb(10, 20, 30)"]);
    }

    #[test]
    fn an_item_word_inside_a_test_field_or_arm_does_not_hide_what_follows() {
        let src = "fn f(k: u8) {
    let s = S {
        #[cfg(test)]
        label: \"x\" as &'static str,
        fill: Color32::from_rgb(3, 3, 3),
        other: Color32::from_rgb(4, 4, 4),
    };
    match k {
        #[cfg(test)]
        0 => z as fn(),
        1 => Color32::from_rgb(5, 5, 5),
        _ => {}
    }
}
#[cfg(test)]
pub(crate) fn p<A, B>(x: A) -> Color32 { Color32::BLUE }
";
        assert_eq!(
            texts(src),
            ["Color32::from_rgb(3, 3, 3)", "Color32::from_rgb(4, 4, 4)", "Color32::from_rgb(5, 5, 5)"]
        );
    }

    #[test]
    fn an_inner_test_attribute_skips_the_rest_of_its_module_only() {
        let src = "mod tests {
    #![cfg(test)]
    use super::*;
    fn t() { let c = Color32::WHITE; }
}
fn g() { let c = Color32::RED; }
";
        assert_eq!(texts(src), ["Color32::RED"]);
    }

    #[test]
    fn an_allow_listed_literal_passes_and_is_counted() {
        let list: &[Allowed] = &[("fan.rs", "Rgba([0, 0, 0, 255])", 1, "fallback")];
        let src = "let s = Rgba([0, 0, 0, 255]);\n";
        let mut seen = [0];
        assert!(check_with(list, &mut seen, "crates/charts/src/fan.rs", src).unwrap_or_default().is_empty());
        assert!(allow_list_problems(list, &seen).is_empty());
        assert_eq!(check_with(list, &mut seen, "crates/charts/src/style.rs", src).unwrap_or_default().len(), 1);
    }

    #[test]
    fn a_stale_entry_or_a_new_copy_is_a_problem() {
        let list: &[Allowed] =
            &[("fan.rs", "Rgba([0, 0, 0, 255])", 1, "fallback"), ("gone.rs", "Color32::RED", 1, "x")];
        let mut seen = [0, 0];
        let src = "let s = Rgba([0, 0, 0, 255]); let t = Rgba([0, 0, 0, 255]);\n";
        assert!(check_with(list, &mut seen, "crates/charts/src/fan.rs", src).unwrap_or_default().is_empty());
        let problems = allow_list_problems(list, &seen);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("gone.rs")) && problems.iter().any(|p| p.contains("fan.rs")));
    }

    #[test]
    fn a_file_that_does_not_lex_is_an_error() {
        assert!(check_with(&[], &mut [], "x.rs", "fn f() { (").is_err());
    }
}
