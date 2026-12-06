//! The scan for size literals in the screens and the charts (docs/07 C7; AGENTS.md rule 14).
//!
//! Sizes, gaps, padding, radii, stroke widths and font sizes come only from craft-theme tokens, or are worked out from
//! a token or from measured text. Most of the UI never names a size: it uses craft-ui parts, whose gaps and padding are
//! enums (`Gap::Tight`, `Pad::Page`, `SlotSize::Content`), and the charts take theirs from `ChartStyle::from_tokens`.
//! This scan is the guard for the places where a number could go. It shares its token walk, its `#[cfg(test)]`
//! skipping and its allow-list with the colour scan (`scan.rs`).
//!
//! **Where a size goes.** In `crates/ui-egui/src` and `crates/charts/src` the scan reads these as sizes:
//!
//! - the arguments of the egui functions and constructors in [`SIZE_FUNCTIONS`] and [`SIZE_CONSTRUCTORS`]: all of
//!   them for `vec2`, `pos2`, `Vec2::new`, `Vec2::splat`, `Margin::same`, `Margin::symmetric`, `CornerRadius::same`,
//!   `FontId::proportional`, `Rect::from_min_size` and the like, and for the `from` conversions into those types; the
//!   size alone for `FontId::new`, `Stroke::new` and `PathStroke::new`; the radius and stroke of the `Shape`,
//!   `RectShape`, `CircleShape` and `PathShape` constructors; and craft-ui's `ColumnWidth::Fixed`;
//! - the size arguments of a method in [`SIZE_METHODS`], whatever the receiver: egui's `add_space`, `set_width`,
//!   `min_size`, `desired_width`, `inner_margin`, `corner_radius`, `stroke`, `expand`, `translate`, `size`,
//!   `allocate_exact_size` and the like, the radius and stroke of the `Painter`'s `circle_filled`, `rect_stroke`,
//!   `line_segment` and the like, and craft-ui's `room_height`, `least_height`, `held_at`, `top_inset`, `dock_gap` and
//!   `float_size`;
//! - every field of a struct literal of a type in [`SIZE_STRUCTS`] (`Margin { left: 8, .. }`, `Stroke { width, .. }`);
//! - a value given to a name that says it is a size, whatever its type: a struct literal's field, a field assigned
//!   with `=`, `+=` or `-=` (`ui.spacing_mut().item_spacing.x = 4.0`), a `let`, `const` or `static`, or what a `fn`
//!   gives back (`fn bar_width(&self) -> f32 { 24.0 }`). A name says it is a size when it is one of [`SIZE_WORDS`] or
//!   ends in `_` and one of them, in either case (`gap`, `bar_width`, `PANEL_MARGIN`). `*=` and `/=` scale a size, so
//!   they are not read.
//!
//! Ratios, weights and counts are not sizes, so `ThumbAspect::new(4, 1)`, `ColumnWidth::fill(1.0)`,
//! `ColumnWidth::Controls(2.0)` (a count of control heights) and `Slider::step(1.0)` are not read.
//!
//! **What is a literal size.** A size is flagged when, after a trailing `.into()` is dropped:
//!
//! 1. it is a tuple or an array with an element that is a literal size (`[8.0, 4.0].into()`, `(1.0, colour)`); or
//! 2. one of its terms, split at the top-level binary `+` and `-`, is a constant other than zero. A constant is made
//!    only of numeric literals, operators, casts to a number type and parentheses: `12.0`, `-8`, `2.0 * 4.0`,
//!    `8 as f32`. So `t.space.md + 4.0` is flagged for its `4.0`: an offset added to a token is a new size; or
//! 3. a term holds a literal size inside it: in parentheses (`(t.gap + 4.0) * 2.0`); as the value of a block, `if` or
//!    `match` (`if compact { 4.0 } else { t.gap }`); or as the argument of a bound or a wrapper in [`WRAPPERS`]
//!    (`width.max(1.0)`, `Some(120.0)`, `f32::from(6u8)`), unless the term is multiplied or divided, where the bound
//!    is on a factor (`w / rows.max(1) as f32`).
//!
//! Everything else passes. Zero passes (`0.0`, `0`, `-0.0`), as no size at all. A term that names something (a token,
//! a variable, a field, or a call such as measured text) is derived, and the literal factors and divisors on it are
//! ratios: `t.space.md * 2.0`, `radius * 0.8`, `-radius`, `vec2(0.0, -radius)`, `rect.height() / 4.0`. So a factor
//! applied to a token passes, and a bare number, or one added to a token, does not. What remains goes in [`ALLOWED`]
//! with its reason and count of copies.
//!
//! Limits: it does not follow names, so a size held under a name that is not a size word
//! (`let room = 12.0; ui.add_space(room)`), or bound by a pattern (`let (w, h) = (120.0, 24.0)`), is not seen, nor is
//! a size type imported under another name or a method called by its path (`Ui::add_space(ui, 12.0)`). Methods are
//! matched by name, whatever the receiver. A place not listed above is not checked. Comments and strings are never
//! flagged; macro bodies are read. An out-of-line test module (`#[cfg(test)] mod tests;` with its own file) is
//! scanned in full.

use std::path::Path;

use proc_macro2::{Delimiter, Spacing, TokenTree};

use crate::scan::{self, Allowed, Finding, declared, group_at, is_zero, path_step, print, split_args, walk};

/// Which arguments of a call are sizes.
#[derive(Clone, Copy)]
enum Args {
    All,
    At(&'static [usize]),
}

impl Args {
    fn has(self, index: usize) -> bool {
        match self {
            Args::All => true,
            Args::At(list) => list.contains(&index),
        }
    }
}

/// Free functions whose arguments are all sizes or positions.
const SIZE_FUNCTIONS: &[&str] = &["vec2", "pos2"];

/// Associated functions and tuple variants that take sizes: the type, the name and which arguments.
const SIZE_CONSTRUCTORS: &[(&str, &str, Args)] = &[
    ("Vec2", "new", Args::All),
    ("Vec2", "splat", Args::All),
    ("Pos2", "new", Args::All),
    ("Margin", "same", Args::All),
    ("Margin", "symmetric", Args::All),
    ("CornerRadius", "same", Args::All),
    ("Rounding", "same", Args::All),
    ("FontId", "new", Args::At(&[0])),
    ("FontId", "proportional", Args::All),
    ("FontId", "monospace", Args::All),
    ("Stroke", "new", Args::At(&[0])),
    ("PathStroke", "new", Args::At(&[0])),
    ("Rect", "from_min_size", Args::All),
    ("Rect", "from_center_size", Args::All),
    ("Rect", "from_min_max", Args::All),
    ("Rect", "from_x_y_ranges", Args::All),
    ("Shape", "line_segment", Args::At(&[1])),
    ("Shape", "line", Args::At(&[1])),
    ("Shape", "dashed_line", Args::At(&[1, 2, 3])),
    ("Shape", "circle_filled", Args::At(&[1])),
    ("Shape", "circle_stroke", Args::At(&[1, 2])),
    ("Shape", "rect_filled", Args::At(&[1])),
    ("Shape", "rect_stroke", Args::At(&[1, 2])),
    ("Shape", "convex_polygon", Args::At(&[2])),
    ("Shape", "hline", Args::All),
    ("Shape", "vline", Args::All),
    ("Vec2", "from", Args::All),
    ("Pos2", "from", Args::All),
    ("Margin", "from", Args::All),
    ("CornerRadius", "from", Args::All),
    ("Rounding", "from", Args::All),
    ("Stroke", "from", Args::All),
    ("RectShape", "new", Args::At(&[1, 3])),
    ("RectShape", "filled", Args::At(&[1])),
    ("RectShape", "stroke", Args::At(&[1, 2])),
    ("CircleShape", "filled", Args::At(&[1])),
    ("CircleShape", "stroke", Args::At(&[1, 2])),
    ("PathShape", "line", Args::At(&[1])),
    ("PathShape", "closed_line", Args::At(&[1])),
    ("PathShape", "convex_polygon", Args::At(&[2])),
    ("ColumnWidth", "Fixed", Args::All),
];

/// Methods that take sizes, whatever the receiver, and which arguments.
const SIZE_METHODS: &[(&str, Args)] = &[
    // egui's `Ui`, containers and widgets.
    ("add_space", Args::All),
    ("set_width", Args::All),
    ("set_height", Args::All),
    ("set_min_width", Args::All),
    ("set_min_height", Args::All),
    ("set_max_width", Args::All),
    ("set_max_height", Args::All),
    ("set_min_size", Args::All),
    ("set_max_size", Args::All),
    ("set_row_height", Args::All),
    ("min_width", Args::All),
    ("max_width", Args::All),
    ("min_height", Args::All),
    ("max_height", Args::All),
    ("min_size", Args::All),
    ("max_size", Args::All),
    ("min_scrolled_height", Args::All),
    ("min_col_width", Args::All),
    ("max_col_width", Args::All),
    ("min_row_height", Args::All),
    ("desired_width", Args::All),
    ("desired_height", Args::All),
    ("default_width", Args::All),
    ("default_height", Args::All),
    ("default_size", Args::All),
    ("exact_width", Args::All),
    ("exact_height", Args::All),
    ("fixed_size", Args::All),
    ("fit_to_exact_size", Args::All),
    ("width", Args::All),
    ("height", Args::All),
    ("size", Args::All),
    ("spacing", Args::All),
    ("inner_margin", Args::All),
    ("outer_margin", Args::All),
    ("corner_radius", Args::All),
    ("rounding", Args::All),
    ("stroke", Args::All),
    ("expand", Args::All),
    ("shrink", Args::All),
    ("expand2", Args::All),
    ("shrink2", Args::All),
    ("translate", Args::All),
    ("allocate_space", Args::All),
    ("allocate_exact_size", Args::At(&[0])),
    ("allocate_at_least", Args::At(&[0])),
    ("allocate_painter", Args::At(&[0])),
    ("add_sized", Args::At(&[0])),
    // egui's `Painter`.
    ("circle_filled", Args::At(&[1])),
    ("circle_stroke", Args::At(&[1, 2])),
    ("rect_filled", Args::At(&[1])),
    ("rect_stroke", Args::At(&[1, 2])),
    ("line_segment", Args::At(&[1])),
    ("hline", Args::All),
    ("vline", Args::All),
    // craft-ui builders that take points.
    ("room_height", Args::All),
    ("least_height", Args::All),
    ("held_at", Args::All),
    ("top_inset", Args::All),
    ("dock_gap", Args::All),
    ("float_size", Args::All),
];

/// The egui types whose struct form holds only sizes and non-numbers (a colour, a font family).
const SIZE_STRUCTS: &[&str] =
    &["Vec2", "Pos2", "Margin", "CornerRadius", "Rounding", "Stroke", "FontId", "Shadow", "Spacing"];

/// The words that make a name a size: the whole name, or its last `_`-separated part, in either case.
const SIZE_WORDS: &[&str] = &[
    "width",
    "height",
    "size",
    "gap",
    "space",
    "spacing",
    "pad",
    "padding",
    "margin",
    "indent",
    "inset",
    "radius",
    "rounding",
    "thickness",
];

/// The calls whose arguments are the size itself: bounds on it, and wrappers around it.
const WRAPPERS: &[&str] = &["max", "min", "clamp", "at_least", "at_most", "Some", "from"];

/// The number types a constant may be cast to.
const NUMBER_TYPES: &[&str] = &["f32", "f64", "u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize"];

/// The literals that stay. Adding one is a claim a reviewer can check; a new copy, or a removed one, fails the scan.
const ALLOWED: &[Allowed] = &[
    (
        "crates/charts/src/timeline.rs",
        "height = (band.height()*0.5).max(1.0)",
        1,
        "a floor of one point under a bar worked out from its lane's height, so a lane squeezed to nothing still shows \
         its bar; no token names a least visible length",
    ),
    (
        "crates/charts/src/timeline.rs",
        "vec2((layout.x(end)-x0).max(1.0), height)",
        1,
        "a floor of one point under a bar's length, so an entry that starts and ends in the same month still shows; \
         no token names a least visible length",
    ),
];

/// Whether `name` says it is a size.
fn size_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SIZE_WORDS.iter().any(|word| name == *word || name.ends_with(&format!("_{word}")))
}

/// Whether `token` is the punctuation `c`.
fn is_punct(token: Option<&TokenTree>, c: char) -> bool {
    matches!(token, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

/// Whether a literal is a number.
fn numeric(token: &TokenTree) -> bool {
    matches!(token, TokenTree::Literal(l) if l.to_string().starts_with(|c: char| c.is_ascii_digit()))
}

/// The tokens of a group.
fn inner(token: &TokenTree) -> Vec<TokenTree> {
    match token {
        TokenTree::Group(g) => g.stream().into_iter().collect(),
        _ => Vec::new(),
    }
}

/// `tokens` without a trailing `.into()`.
fn without_into(tokens: &[TokenTree]) -> &[TokenTree] {
    if let [rest @ .., dot, TokenTree::Ident(into), TokenTree::Group(args)] = tokens
        && is_punct(Some(dot), '.')
        && into == "into"
        && args.delimiter() == Delimiter::Parenthesis
        && args.stream().is_empty()
    {
        rest
    } else {
        tokens
    }
}

/// The terms of an expression: its tokens split at the top-level binary `+` and `-`. A sign is binary when it follows
/// a literal, a name, a group or a `?`; otherwise it is unary and stays with its term.
fn terms(tokens: &[TokenTree]) -> Vec<&[TokenTree]> {
    let mut out = Vec::new();
    let mut start = 0;
    for (k, token) in tokens.iter().enumerate() {
        let sign =
            matches!(token, TokenTree::Punct(p) if matches!(p.as_char(), '+' | '-') && p.spacing() == Spacing::Alone);
        let after_operand = k > start
            && match tokens.get(k - 1) {
                Some(TokenTree::Punct(p)) => p.as_char() == '?',
                Some(_) => true,
                None => false,
            };
        if sign && after_operand {
            out.push(tokens.get(start..k).unwrap_or_default());
            start = k + 1;
        }
    }
    out.push(tokens.get(start..).unwrap_or_default());
    out.into_iter().filter(|t| !t.is_empty()).collect()
}

/// Whether a term is a constant: numeric literals, operators, casts to a number type and parentheses around a
/// constant, with at least one number.
fn constant(term: &[TokenTree]) -> bool {
    let mut number = false;
    for token in term {
        let ok = match token {
            TokenTree::Literal(_) => {
                number |= numeric(token);
                numeric(token)
            }
            TokenTree::Punct(p) => p.as_char() != ',',
            TokenTree::Ident(word) => {
                let word = word.to_string();
                word == "as" || NUMBER_TYPES.contains(&word.as_str())
            }
            TokenTree::Group(g) if g.delimiter() == Delimiter::Parenthesis => {
                let inside = inner(token);
                number |= inside.iter().any(numeric);
                constant(&inside)
            }
            TokenTree::Group(_) => false,
        };
        if !ok {
            return false;
        }
    }
    number
}

/// Whether every number in a constant is zero.
fn all_zero(term: &[TokenTree]) -> bool {
    term.iter().all(|token| match token {
        TokenTree::Literal(_) => is_zero(std::slice::from_ref(token)),
        TokenTree::Group(_) => all_zero(&inner(token)),
        _ => true,
    })
}

/// Whether the tokens at `k` are a match arm's `=>`.
fn is_arrow(tokens: &[TokenTree], k: usize) -> bool {
    matches!(tokens.get(k), Some(TokenTree::Punct(p)) if p.as_char() == '=' && p.spacing() == Spacing::Joint)
        && is_punct(tokens.get(k + 1), '>')
}

/// The values a block gives back: its last statement, or each match arm's expression.
fn block_values(tokens: &[TokenTree]) -> Vec<&[TokenTree]> {
    if (0..tokens.len()).any(|k| is_arrow(tokens, k)) {
        split_args(tokens)
            .into_iter()
            .filter_map(|arm| arm.get((0..arm.len()).find(|&k| is_arrow(arm, k))? + 2..))
            .collect()
    } else {
        tokens.split(|t| is_punct(Some(t), ';')).next_back().into_iter().collect()
    }
}

/// Whether a size is a literal size (see the module doc).
fn literal_size(tokens: &[TokenTree]) -> bool {
    let tokens = without_into(tokens);
    if let [group @ TokenTree::Group(g)] = tokens {
        let inside = inner(group);
        match g.delimiter() {
            Delimiter::Bracket => return split_args(&inside).iter().any(|e| literal_size(e)),
            Delimiter::Parenthesis => return split_args(&inside).iter().any(|e| literal_size(e)),
            _ => {}
        }
    }
    terms(tokens).iter().any(|term| literal_term(term))
}

/// Whether one term is a literal size: a constant other than zero, or a literal size inside it.
fn literal_term(term: &[TokenTree]) -> bool {
    if constant(term) {
        return !all_zero(term);
    }
    // A bound on a factor or a divisor (`w / rows.max(1) as f32`) is not a bound on the size.
    let scaled = term.iter().any(|t| matches!(t, TokenTree::Punct(p) if matches!(p.as_char(), '*' | '/' | '%')));
    term.iter().enumerate().any(|(k, token)| {
        let TokenTree::Group(g) = token else { return false };
        let inside = inner(token);
        match g.delimiter() {
            Delimiter::Brace => block_values(&inside).iter().any(|value| literal_size(value)),
            Delimiter::Parenthesis => match k.checked_sub(1).and_then(|p| term.get(p)) {
                // A call's arguments: sizes only when they bound or wrap one.
                Some(TokenTree::Ident(name)) => {
                    !scaled
                        && WRAPPERS.contains(&name.to_string().as_str())
                        && split_args(&inside).iter().any(|a| literal_size(a))
                }
                Some(TokenTree::Punct(p)) if matches!(p.as_char(), '>' | '!') => false,
                _ => literal_size(&inside),
            },
            _ => false,
        }
    })
}

/// Whether some argument of a call, of those `args` names, is a literal size.
fn literal_args(call: &[TokenTree], args: Args) -> bool {
    split_args(call).iter().enumerate().any(|(index, arg)| args.has(index) && literal_size(arg))
}

/// The tokens from `start` up to the first top-level `;` or `,`.
fn value_from(tokens: &[TokenTree], start: usize) -> &[TokenTree] {
    let rest = tokens.get(start..).unwrap_or_default();
    let end = rest.iter().position(|t| is_punct(Some(t), ';') || is_punct(Some(t), ',')).unwrap_or(rest.len());
    rest.get(..end).unwrap_or_default()
}

/// A call to a size function, constructor or method at `i`.
fn call_at(tokens: &[TokenTree], i: usize, found: &mut Vec<Finding>) {
    let Some(TokenTree::Ident(word)) = tokens.get(i) else { return };
    let word = word.to_string();
    let line = tokens.get(i).map_or(0, |t| t.span().start().line);
    let after_dot = is_punct(i.checked_sub(1).and_then(|p| tokens.get(p)), '.');
    let after_fn = matches!(i.checked_sub(1).and_then(|p| tokens.get(p)), Some(TokenTree::Ident(w)) if w == "fn");
    // A method: `.name(..)`.
    if after_dot && let Some(call) = group_at(tokens, i + 1, Delimiter::Parenthesis) {
        if let Some((_, args)) = SIZE_METHODS.iter().find(|(name, _)| *name == word)
            && literal_args(&call, *args)
        {
            found.push(Finding { line, text: print(tokens.get(i..i + 2).unwrap_or_default()) });
        }
        return;
    }
    // A free function: `vec2(..)`, also as `egui::vec2(..)`.
    if !after_fn
        && SIZE_FUNCTIONS.contains(&word.as_str())
        && let Some(call) = group_at(tokens, i + 1, Delimiter::Parenthesis)
    {
        if literal_args(&call, Args::All) {
            found.push(Finding { line, text: print(tokens.get(i..i + 2).unwrap_or_default()) });
        }
        return;
    }
    // An associated function or tuple variant: `Margin::same(..)`, `ColumnWidth::Fixed(..)`.
    if let Some(name_at) = path_step(tokens, i + 1)
        && let Some(call) = group_at(tokens, name_at + 1, Delimiter::Parenthesis)
    {
        let name = tokens.get(name_at).map(ToString::to_string).unwrap_or_default();
        if let Some((_, _, args)) = SIZE_CONSTRUCTORS.iter().find(|(ty, n, _)| *ty == word && *n == name)
            && literal_args(&call, *args)
        {
            found.push(Finding { line, text: print(tokens.get(i..name_at + 2).unwrap_or_default()) });
        }
    }
}

/// A struct literal's fields at the brace group `i`: every numeric field of a size type, and a size-named field of any
/// other.
fn fields_at(tokens: &[TokenTree], i: usize, found: &mut Vec<Finding>) {
    let Some(brace @ TokenTree::Group(g)) = tokens.get(i) else { return };
    if g.delimiter() != Delimiter::Brace {
        return;
    }
    let before = i.checked_sub(1);
    let ty = match before.and_then(|p| tokens.get(p)) {
        Some(TokenTree::Ident(ty)) if before.is_some_and(|p| !declared(tokens, p)) => Some(ty.to_string()),
        _ => None,
    };
    let inside = inner(brace);
    let mut fields = Vec::new();
    for field in split_args(&inside) {
        if let [TokenTree::Ident(name), TokenTree::Punct(colon), value @ ..] = field
            && colon.as_char() == ':'
            && colon.spacing() == Spacing::Alone
            && !value.is_empty()
        {
            fields.push((name.to_string(), value, field));
        }
    }
    let line = brace.span().start().line;
    if ty.is_some_and(|ty| SIZE_STRUCTS.contains(&ty.as_str())) {
        if fields.iter().any(|(_, value, _)| literal_size(value)) {
            let at = before.unwrap_or(i);
            found.push(Finding { line, text: print(tokens.get(at..=i).unwrap_or_default()) });
        }
        return;
    }
    for (name, value, field) in fields {
        if size_name(&name) && literal_size(value) {
            let line = field.first().map_or(line, |t| t.span().start().line);
            found.push(Finding { line, text: format!("{name}: {}", print(value)) });
        }
    }
}

/// A `let`, `const` or `static` of a size-named binding at `i`, or a size-named `fn` whose body gives back a literal.
fn binding_at(tokens: &[TokenTree], i: usize, found: &mut Vec<Finding>) {
    let Some(TokenTree::Ident(word)) = tokens.get(i) else { return };
    if !matches!(word.to_string().as_str(), "let" | "const" | "static" | "fn") {
        return;
    }
    let mut j = i + 1;
    if matches!(tokens.get(j), Some(TokenTree::Ident(w)) if w == "mut") {
        j += 1;
    }
    let Some(TokenTree::Ident(name)) = tokens.get(j) else { return };
    let name = name.to_string();
    if !size_name(&name) {
        return;
    }
    let line = word.span().start().line;
    if word == "fn" {
        // The body: the first brace after the name, unless a `;` ends a declaration first.
        let rest = tokens.get(j..).unwrap_or_default();
        let body = rest.iter().take_while(|t| !is_punct(Some(t), ';')).find_map(|t| match t {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => Some(inner(t)),
            _ => None,
        });
        if let Some(body) = body {
            for value in block_values(&body).into_iter().filter(|value| literal_size(value)) {
                found.push(Finding { line, text: format!("fn {name} -> {}", print(value)) });
            }
        }
        return;
    }
    let rest = value_from(tokens, j);
    let Some(eq) = rest
        .iter()
        .position(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == '=' && p.spacing() == Spacing::Alone))
    else {
        return;
    };
    let value = rest.get(eq + 1..).unwrap_or_default();
    if literal_size(value) {
        found.push(Finding { line, text: format!("{name} = {}", print(value)) });
    }
}

/// An assignment to a size-named field at the `=` at `i`: `self.gap = 4.0`, `spacing.item_spacing.x += 2.0`.
fn assignment_at(tokens: &[TokenTree], i: usize, found: &mut Vec<Finding>) {
    let Some(TokenTree::Punct(eq)) = tokens.get(i) else { return };
    if eq.as_char() != '=' || eq.spacing() != Spacing::Alone {
        return;
    }
    let Some(mut t) = i.checked_sub(1) else { return };
    let mut operator = "=";
    match tokens.get(t) {
        Some(TokenTree::Punct(p)) if p.spacing() == Spacing::Joint && matches!(p.as_char(), '+' | '-') => {
            operator = if p.as_char() == '+' { "+=" } else { "-=" };
            let Some(before) = t.checked_sub(1) else { return };
            t = before;
        }
        Some(TokenTree::Ident(_)) => {}
        // `==`, `<=`, `*=` (a factor) and the like.
        _ => return,
    }
    let mut chain = Vec::new();
    let mut field = false;
    while let Some(TokenTree::Ident(name)) = tokens.get(t) {
        chain.push(name.to_string());
        match t.checked_sub(1) {
            Some(dot) if is_punct(tokens.get(dot), '.') => {
                field = true;
                match dot.checked_sub(1) {
                    Some(before) => t = before,
                    None => break,
                }
            }
            _ => break,
        }
    }
    if !field || !chain.iter().any(|name| size_name(name)) {
        return;
    }
    let value = value_from(tokens, i + 1);
    if literal_size(value) {
        chain.reverse();
        let line = eq.span().start().line;
        found.push(Finding { line, text: format!("{} {operator} {}", chain.join("."), print(value)) });
    }
}

/// The size literals in a file's tokens.
fn find(tokens: &[TokenTree]) -> Vec<Finding> {
    let mut found = Vec::new();
    walk(tokens, &mut |tokens, i| {
        call_at(tokens, i, &mut found);
        fields_at(tokens, i, &mut found);
        binding_at(tokens, i, &mut found);
        assignment_at(tokens, i, &mut found);
        None
    });
    found
}

/// The size scan.
const SCAN: scan::Scan = scan::Scan {
    name: "sizes",
    what: "size literals",
    finding: "a size literal",
    advice: "take the size from a craft-theme token or work it out from one, or allow-list it with a reason in \
             xtask/src/sizes.rs",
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
    fn every_form_of_size_literal_is_flagged() {
        let src = "fn paint(ui: &mut Ui, t: &Tokens, p: &Painter) {
    ui.add_space(12.0);
    let a = egui::vec2(8.0, 0.0);
    let b = Vec2::splat(4.0);
    let c = Margin::same(8);
    let d = FontId::proportional(14.0);
    let e = FontId::new(13.5, family);
    let f = Stroke::new(1.0, colour);
    let g = Margin { left: 8, right: 0, top: 0, bottom: 0 };
    p.rect_stroke(rect, 4.0, stroke, kind);
    p.circle_filled(at, 3.0, colour);
    frame.stroke((2.0, colour));
    ui.set_min_size([120.0, 24.0].into());
    ui.add_space(t.space.md + 4.0);
    ui.add_space((t.gap + 4.0) * 2.0);
    ui.add_space(if compact { 4.0 } else { t.gap });
    ui.add_space(match k { 0 => t.gap, _ => 6.0 });
    ui.add_space(-8.0);
    ui.add_space(2.0 * 4.0);
    ui.add_space(8 as f32);
    ui.add_space(t.gap.max(2.0));
    ColumnSpec::new(key, header, ColumnWidth::Fixed(120.0));
    builder.least_height(32.0);
    ui.spacing_mut().item_spacing.x = 4.0;
    style.bar_width += 2.0;
    let s = ChartStyle { gap: 6.0, ..base };
    let gap = 12.0;
    let row_height: f32 = 20.0;
    let v = match k {
        0 => vec2(1.0, 2.0),
        _ => Shape::circle_filled(at, 5.0, colour),
    };
    vec![pos2(3.0, 4.0)];
    ui.add_space(f32::from(6u8));
    ui.add_space(t.gap()? + 2.0);
    stack.height(Some(120.0));
    let r = RectShape::filled(rect, 2, colour);
    let m = Margin::from(4.0);
    let c = Shape::Circle(CircleShape { center, radius: 4.0, fill, stroke });
}
const PANEL_MARGIN: f32 = 16.0;
fn bar_height(&self) -> f32 { 24.0 }
";
        assert_eq!(
            texts(src),
            [
                "add_space(12.0)",
                "vec2(8.0, 0.0)",
                "Vec2::splat(4.0)",
                "Margin::same(8)",
                "FontId::proportional(14.0)",
                "FontId::new(13.5, family)",
                "Stroke::new(1.0, colour)",
                "Margin { left: 8, right: 0, top: 0, bottom: 0 }",
                "rect_stroke(rect, 4.0, stroke, kind)",
                "circle_filled(at, 3.0, colour)",
                "stroke((2.0, colour))",
                "set_min_size([120.0, 24.0].into())",
                "add_space(t.space.md+4.0)",
                "add_space((t.gap+4.0)*2.0)",
                "add_space(if compact { 4.0 } else { t.gap })",
                "add_space(match k { 0=>t.gap, _=>6.0 })",
                "add_space(-8.0)",
                "add_space(2.0*4.0)",
                "add_space(8 as f32)",
                "add_space(t.gap.max(2.0))",
                "ColumnWidth::Fixed(120.0)",
                "least_height(32.0)",
                "item_spacing.x = 4.0",
                "style.bar_width += 2.0",
                "gap: 6.0",
                "gap = 12.0",
                "row_height = 20.0",
                "vec2(1.0, 2.0)",
                "Shape::circle_filled(at, 5.0, colour)",
                "pos2(3.0, 4.0)",
                "add_space(f32::from(6u8))",
                "add_space(t.gap()?+2.0)",
                "height(Some(120.0))",
                "RectShape::filled(rect, 2, colour)",
                "Margin::from(4.0)",
                "radius: 4.0",
                "PANEL_MARGIN = 16.0",
                "fn bar_height -> 24.0",
            ]
        );
    }

    #[test]
    fn zero_derived_and_ratio_sizes_pass() {
        let src = "pub struct ChartStyle { pub gap: f32, pub bar_width: f32 }
impl ChartStyle {
    fn width(&self) -> f32 { self.gap * 2.0 }
    fn height(&self) -> f32;
    fn size(&self) -> f32 { if self.gap > 0.0 { self.gap } else { 0.0 } }
}
fn paint(ui: &mut Ui, t: &Tokens, p: &Painter, radius: f32, style: &ChartStyle) {
    ui.add_space(0.0);
    ui.add_space(t.space.md * 2.0);
    ui.add_space(t.gap / 2.0 - 0.0);
    let corners = [center + vec2(0.0, -radius), center + vec2(radius * 0.8, radius * 0.8)];
    let origin = pos2(0.0, 0.0);
    p.rect_stroke(rect, 0.0, Stroke::new(style.grid_width, colour), kind);
    p.circle_stroke(at, style.line_width * 2.0, marker);
    let gutter = (width - x).max(0.0);
    let height = rect.height() / 4.0;
    let size = galley.size().x;
    let font = FontId::new(caption.size, family(caption.font));
    let bar_width = tokens.size.control.md * 2.0;
    ui.add_space(w / rows.max(1) as f32);
    ColumnSpec::new(key, header, ColumnWidth::fill(1.0));
    ColumnSpec::new(key, header, ColumnWidth::Controls(2.0));
    Picture::painter(name, ThumbAspect::new(4, 1), paint);
    Slider::new(value, 0.0..=top).step(1.0).show(ui);
    let share = x.clamp(0.0, 1.0);
    let x = rect.width();
    let s = ChartStyle { gap: tokens.space.gap.tight, bar_width };
    if self.gap == 4.0 || style.bar_width <= 2.0 { style.bar_width *= 2.0; }
    let label: &'static str = \"width: 12.0\";
    // ui.add_space(12.0);
    let k = Growth::Fixed(0.03);
    ui.add_space(t.gap * f32::from(2u8));
    let pad = Some(t.space.md);
    self.selected = 3.0;
}
";
        assert!(texts(src).is_empty(), "{:?}", texts(src));
    }

    #[test]
    fn test_only_code_is_not_flagged_but_code_after_it_is() {
        let src = "#[cfg(test)]
mod tests { fn t(ui: &mut Ui) { ui.add_space(9.0); } }
#[cfg(test)]
const GAP: f32 = 4.0;
#[cfg(test)]
fn p<A, B>(ui: &mut Ui) { ui.add_space(3.0); }
mod inner {
    #![cfg(test)]
    fn t(ui: &mut Ui) { ui.add_space(7.0); }
}
fn f(ui: &mut Ui, k: u8) {
    let s = S {
        #[cfg(test)]
        label: \"x\" as &'static str,
        gap: 5.0,
    };
    match k {
        #[cfg(test)]
        0 => z as fn(),
        1 => ui.add_space(6.0),
        _ => {}
    }
}
";
        let found = check_with(&[], &mut [], "x.rs", src).unwrap_or_default();
        let lines: Vec<(usize, &str)> = found.iter().map(|f| (f.line, f.text.as_str())).collect();
        assert_eq!(lines, [(15, "gap: 5.0"), (20, "add_space(6.0)")]);
    }

    #[test]
    fn an_allow_listed_size_passes_once_per_counted_copy_in_its_file_only() {
        let list: &[Allowed] = &[("timeline.rs", "add_space(1.0)", 1, "reason")];
        let mut seen = [0];
        let one = "fn f(ui: &mut Ui) { ui.add_space(1.0); }";
        assert!(check_with(list, &mut seen, "crates/charts/src/timeline.rs", one).unwrap_or_default().is_empty());
        assert!(allow_list_problems(list, &seen).is_empty());
        assert_eq!(check_with(list, &mut seen, "crates/charts/src/frame.rs", one).unwrap_or_default().len(), 1);
    }

    #[test]
    fn a_new_copy_or_a_stale_entry_is_a_problem() {
        let list: &[Allowed] = &[("timeline.rs", "add_space(1.0)", 1, "reason"), ("gone.rs", "vec2(1.0, 1.0)", 1, "x")];
        let mut seen = [0, 0];
        let two = "fn f(ui: &mut Ui) { ui.add_space(1.0); ui.add_space(1.0); }";
        assert!(check_with(list, &mut seen, "crates/charts/src/timeline.rs", two).unwrap_or_default().is_empty());
        let problems = allow_list_problems(list, &seen);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("gone.rs")) && problems.iter().any(|p| p.contains("timeline.rs")));
    }
}
