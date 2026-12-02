//! The neutrality scan (docs/07 §14.6, P2): no country term appears anywhere in `crates/core`, in
//! an identifier, a comment, a string or any other file. Each word is compared whole and in
//! segments split at underscores, case changes and letter–digit boundaries, lower-cased, so
//! `roth_ira`, `RothIra` and `ISAs` fail while `growth`, `disable` and the number `401` pass. A
//! number joined to letters (`401k`) is also compared joined, and currency symbols fail on sight.

use std::path::{Path, PathBuf};

/// Country terms that must not appear in the core. Segments, lower-case.
const DENY: &[&str] = &[
    // Places, peoples and currencies.
    "uk", "gb", "britain", "british", "england", "scotland", "scottish", "wales", "welsh", "usa", "america", "american",
    "gbp", "usd", "dollar", "dollars", "pound", "pounds", "sterling", // Agencies.
    "hmrc", "dwp", "irs", "ssa", // Wrappers, allowances and programmes of one country.
    "isa", "isas", "lisa", "lisas", "sipp", "sipps", "mpaa", "ufpls", "pcls", "lsa", "lsdba", "nmpa", "paye", "nic",
    "nics", "cgt", "iht", "sdlt", "lbtt", "roth", "ira", "iras", "hsa", "hsas", "rmd", "rmds", "irmaa", "magi", "aca",
    "fica", "medicare", "medicaid", "social", "federal", "pia", "aime", "401k", "403b", "457b",
    // More places, and the region codes the spec uses within one country.
    "ireland", "irish", "sct", "wls", "nir",
];

/// Currency symbols that name one country's money.
const SYMBOLS: &[char] = &['£', '$'];

/// This file holds the deny-list, so the scan leaves it out.
const SELF: &str = "neutrality.rs";

/// Splits text into lower-case segments: words, then case changes and letter–digit boundaries.
fn segments(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()) {
        let mut current = String::new();
        let mut prev: Option<char> = None;
        let mut chars = word.chars().peekable();
        while let Some(c) = chars.next() {
            if let Some(p) = prev {
                let next_lower = chars.peek().is_some_and(|n| n.is_ascii_lowercase());
                let boundary = (p.is_ascii_lowercase() && c.is_ascii_uppercase())
                    || (p.is_ascii_uppercase() && c.is_ascii_uppercase() && next_lower)
                    || (p.is_ascii_digit() != c.is_ascii_digit());
                if boundary && !current.is_empty() {
                    out.push(current.to_ascii_lowercase());
                    current.clear();
                }
            }
            current.push(c);
            prev = Some(c);
        }
        if !current.is_empty() {
            out.push(current.to_ascii_lowercase());
        }
    }
    out
}

/// Writes a number's one-letter suffix in brackets, `401(k)`, as `401k`.
fn join_bracketed_suffix(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let after_digit = i > 0 && chars.get(i - 1).is_some_and(char::is_ascii_digit);
        let letter = chars.get(i + 1).filter(|l| l.is_ascii_alphabetic());
        match (c, after_digit, letter, chars.get(i + 2)) {
            ('(', true, Some(&l), Some(')')) => {
                out.push(l);
                i += 3;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The deny-list terms and currency symbols found in `text`.
fn findings(text: &str) -> Vec<String> {
    let text = join_bracketed_suffix(text);
    let mut out: Vec<String> = text.chars().filter(|c| SYMBOLS.contains(c)).map(String::from).collect();
    for word in text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()) {
        let parts = segments(word);
        let joined = parts.windows(2).map(|pair| pair.concat());
        let whole = std::iter::once(word.to_ascii_lowercase());
        let mut hits: Vec<String> =
            parts.iter().cloned().chain(joined).chain(whole).filter(|w| DENY.contains(&w.as_str())).collect();
        hits.sort();
        hits.dedup();
        out.extend(hits);
    }
    out
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            all_files(&path, out)?;
        } else if path.file_name().is_some_and(|n| n != SELF) {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn the_core_names_no_country() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    all_files(root, &mut files).expect("read crates/core");
    assert!(files.len() > 10, "the scan found too few files in {}", root.display());
    let mut problems = Vec::new();
    for file in files {
        let bytes = std::fs::read(&file).expect("read file");
        let text = String::from_utf8_lossy(&bytes);
        for (n, line) in text.lines().enumerate() {
            for term in findings(line) {
                problems.push(format!("{}:{}: `{term}`", file.display(), n + 1));
            }
        }
    }
    assert!(problems.is_empty(), "country terms in crates/core (docs/07 P2):\n{}", problems.join("\n"));
}

#[test]
fn terms_in_any_form_fail() {
    for text in [
        "roth_ira",
        "RothIra",
        "let wrapper = \"ISA\";",
        "// paid to HMRC each year",
        "fn mpaa_triggered()",
        "MpaaTriggered",
        "IRMAASurcharge",
        "scottishTaxpayer",
        "uk_rates",
        "rates.uk",
        "Social Security",
        "the deceased's ISAs",
        "two IRAs",
        "RMDs",
        "SIPPs",
        "HSAs",
        "a 401k",
        "a 401(k) plan",
        "457b",
        "region \"sct\"",
        "Ireland",
        "costs £5",
        "costs $5",
    ] {
        assert!(!findings(text).is_empty(), "the scan missed a country term in {text:?}");
    }
}

#[test]
fn near_misses_pass() {
    for text in [
        "growth",
        "disable",
        "401",
        "visa",
        "Isabel",
        "magic",
        "irate",
        "fiscal_year",
        "aside",
        "usage",
        "PensionTaxFree",
        "StatePension",
        "Lozano",
        "socialise",
        "eng",
        "utopia",
        "1.5",
        "Piano",
        "PIAno",
    ] {
        assert!(findings(text).is_empty(), "the scan flagged a near-miss {text:?}: {:?}", findings(text));
    }
}
