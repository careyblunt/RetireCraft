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
//! `#[cfg(test)]`, and the rest of the file or module after an inner `#![cfg(test)]`. The token walk, the printing and
//! the allow-list are shared with the size scan (`scan.rs`).
//!
//! Limits: it does not follow names, so a colour type imported under another name, or a channel held in a `const`, is
//! not seen. An out-of-line test module (`#[cfg(test)] mod tests;` with its own file) is scanned in full. Colour types
//! not named above are not checked.

use std::path::Path;

use proc_macro2::{Delimiter, Spacing, TokenTree};

use crate::scan::{
    self, Allowed, Finding, array_elements, declared, group_at, is_zero, path_step, print, split_args, walk,
};

/// The colour types of egui and craft-theme.
const COLOUR_TYPES: &[&str] = &["Color32", "Rgba", "Hsva", "HsvaGamma", "Srgba", "Oklch", "Oklab", "Hsb", "Lab"];

/// The colour types whose struct form has an alpha field `a`. In `Lab` and `Oklab`, `a` is a colour axis.
const ALPHA_FIELD_TYPES: &[&str] = &["Hsva", "HsvaGamma", "Srgba"];

/// The literals that stay. Adding one is a claim a reviewer can check; a new copy, or a removed one, fails the scan.
const ALLOWED: &[Allowed] = &[(
    "crates/charts/src/fan.rs",
    "Rgba([0, 0, 0, 255])",
    2,
    "the fallback of `pick` and `readable` for an empty candidate list, which the chart styles never pass; every \
     candidate they pass is a token",
)];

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

/// The colour literal at `tokens[i]`, if one starts there, and the index to go on from when the scan has read past it.
fn colour_at(tokens: &[TokenTree], i: usize, found: &mut Vec<Finding>) -> Option<usize> {
    let token = tokens.get(i)?;
    let line = token.span().start().line;
    match token {
        TokenTree::Ident(ty) if COLOUR_TYPES.contains(&ty.to_string().as_str()) => {
            let ty = ty.to_string();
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
                        return Some(name_at + 2);
                    }
                }
            } else if let Some(inner) = group_at(tokens, i + 1, Delimiter::Parenthesis) {
                // The tuple form, `Rgba([r, g, b, a])`. A `struct Rgba(..)` declaration has no literal channel.
                if literal_colour(&split_args(&inner)) {
                    found.push(Finding { line, text: print(tokens.get(i..i + 2).unwrap_or_default()) });
                }
            } else if let Some(inner) = group_at(tokens, i + 1, Delimiter::Brace)
                && !declared(tokens, i)
                && literal_fields(&ty, &inner)
            {
                // The struct form, `Srgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }`.
                found.push(Finding { line, text: print(tokens.get(i..i + 2).unwrap_or_default()) });
                return Some(i + 2);
            }
            None
        }
        TokenTree::Literal(lit) => {
            let text = lit.to_string();
            if is_hex_colour(&text) {
                found.push(Finding { line, text });
            }
            None
        }
        _ => None,
    }
}

/// The colour literals in a file's tokens.
fn find(tokens: &[TokenTree]) -> Vec<Finding> {
    let mut found = Vec::new();
    walk(tokens, &mut |tokens, i| colour_at(tokens, i, &mut found));
    found
}

/// The colour scan.
const SCAN: scan::Scan = scan::Scan {
    name: "colours",
    what: "colour literals",
    finding: "a colour literal",
    advice: "take the colour from a craft-theme token, or allow-list it with a reason in xtask/src/colours.rs",
    allowed: ALLOWED,
    find,
};

/// Runs the check over [`scan::SCANNED`] under `root`. True when nothing is flagged and every allow-list entry matches
/// its count.
pub fn run(root: &Path) -> bool {
    scan::run(&SCAN, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::allow_list_problems;

    fn check_with(list: &[Allowed], seen: &mut [usize], path: &str, src: &str) -> Result<Vec<Finding>, String> {
        scan::check_with(find, list, seen, path, src)
    }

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
