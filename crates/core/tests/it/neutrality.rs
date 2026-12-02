//! The neutrality scan (docs/07 §14.6, P2): no country term appears in `crates/core/src`, in an
//! identifier, a comment or a string. Each identifier is split into segments at underscores, case
//! changes and letter–digit boundaries, lower-cased, and compared whole, so `roth_ira` and
//! `RothIra` fail while `growth`, `disable` and the number `401` pass.

use std::path::{Path, PathBuf};

/// Country terms that must not appear in the core. Segments, lower-case.
const DENY: &[&str] = &[
    // Places, peoples and currencies.
    "uk", "gb", "britain", "british", "england", "scotland", "scottish", "wales", "welsh", "usa", "america", "american",
    "gbp", "usd", "dollar", "dollars", "pound", "pounds", "sterling", // Agencies.
    "hmrc", "dwp", "irs", "ssa", // Wrappers, allowances and programmes of one country.
    "isa", "isas", "lisa", "sipp", "sipps", "mpaa", "ufpls", "pcls", "lsa", "lsdba", "nmpa", "paye", "nic", "roth",
    "ira", "iras", "hsa", "hsas", "rmd", "rmds", "irmaa", "magi", "aca", "fica", "medicare", "medicaid", "social",
    "federal",
];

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

/// The deny-list terms found in `text`, one entry per occurrence.
fn findings(text: &str) -> Vec<String> {
    segments(text).into_iter().filter(|s| DENY.contains(&s.as_str())).collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn the_core_names_no_country() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files).expect("read crates/core/src");
    assert!(files.len() > 10, "the scan found too few files in {}", src.display());
    let mut problems = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("read source file");
        for (n, line) in text.lines().enumerate() {
            for term in findings(line) {
                problems.push(format!("{}:{}: `{term}`", file.display(), n + 1));
            }
        }
    }
    assert!(problems.is_empty(), "country terms in crates/core/src (docs/07 P2):\n{}", problems.join("\n"));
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
    ] {
        assert!(findings(text).is_empty(), "the scan flagged a near-miss {text:?}: {:?}", findings(text));
    }
}
