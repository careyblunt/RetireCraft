//! The warnings' English texts and the one shape of a warning (docs/07 §7.6, §9.2, #110).
//!
//! Every UK and US warning code has a text, and every argument a text uses is in that code's data. The packs name
//! their warning codes where they raise them, as literals or as `&str` constants of their own; they have no list of
//! them. So the codes and their data are read from the sources of the core and the packs: a code is a string literal
//! passed to a call or given as a `code:`, or a constant whose value is one given as a `code:` or passed to a call
//! whose name says it makes a warning (`warning`, `account_warning`, `about`), whose statement goes on to give its data
//! as `json!(...)` (whose keys are the data's names) or `Value::Null` (no data), or that `issue_warning` wraps (an
//! Issue's code, path and message). A new warning raised this way is found without a list to keep. The texts' own
//! files are left out of the scan.

use retirecraft_core::{CORE_WARNING_TEXTS, TextArg, WarningText};
use retirecraft_ops::project::Output;
use retirecraft_ops::warning::{OpWarning, WarningTextsOut, no_description};
use retirecraft_ops::{Session, call, packs, sample};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// One place a warning is raised.
#[derive(Debug)]
struct Site {
    code: String,
    file: String,
    /// The names of its data.
    keys: BTreeSet<String>,
    /// The fields of its data whose value is a string literal, with that value: a text whose `when` asks for
    /// another value is not for this warning.
    values: BTreeMap<String, String>,
    /// Whether it names the account it concerns.
    account: bool,
}

/// The files of the texts themselves: the core's and each pack's. A code they name is not a code raised.
fn text_files() -> Vec<PathBuf> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let core = crates.join("core").join("src").join("warning_text.rs");
    let packs =
        ["juris-uk", "juris-us", "juris-test"].map(|name| crates.join(name).join("src").join("warning_texts.rs"));
    std::iter::once(core).chain(packs).filter_map(|path| path.canonicalize().ok()).collect()
}

/// The Rust sources under `dir`, the texts' own files left out.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let texts = text_files();
    for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()) {
        let is_text = path.canonicalize().is_ok_and(|p| texts.contains(&p));
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !is_text {
            out.push(path);
        }
    }
}

#[test]
fn the_texts_own_files_are_all_found_and_raise_no_warning() {
    // The scan leaves these files out, so a warning raised in one would go unchecked.
    let files = text_files();
    assert_eq!(files.len(), 4, "the core's and the three packs' text files: {files:?}");
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap_or_default();
        let raised = ["Warning {", "warning(", "warn("].iter().any(|needle| source.contains(needle));
        assert!(!raised, "{} raises a warning; it holds texts only", file.display());
    }
}

/// The text of `src` from `from` to `to`.
fn text(src: &[char], from: usize, to: usize) -> String {
    src.get(from..to).unwrap_or_default().iter().collect()
}

/// Past the string literal whose opening quote is at `i`: its content and the index of its closing quote.
fn read_string(src: &[char], mut i: usize) -> (String, usize) {
    let mut content = String::new();
    i += 1;
    while let Some(&c) = src.get(i) {
        match c {
            '"' => break,
            '\\' => {
                content.extend(src.get(i + 1));
                i += 2;
            }
            _ => {
                content.push(c);
                i += 1;
            }
        }
    }
    (content, i)
}

/// The string literals of `src`, outside comments and char literals: each one's content, and where its quotes are.
fn literals(src: &[char]) -> Vec<(String, usize, usize)> {
    let at = |i: usize| src.get(i).copied().unwrap_or('\0');
    let mut out = Vec::new();
    let mut i = 0;
    while i < src.len() {
        match at(i) {
            '/' if at(i + 1) == '/' => {
                while i < src.len() && at(i) != '\n' {
                    i += 1;
                }
            }
            '\'' if at(i + 1) == '\\' => {
                i += 2;
                while i < src.len() && at(i) != '\'' {
                    i += 1;
                }
                i += 1;
            }
            '\'' if at(i + 2) == '\'' => i += 3,
            '"' => {
                let (content, end) = read_string(src, i);
                out.push((content, i, end));
                i = end + 1;
            }
            _ => i += 1,
        }
    }
    out
}

fn is_code(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

/// The names of the object `json!(` opens at `i`, each with its value where that is a string literal; none for
/// anything else.
fn json_keys(src: &[char], mut i: usize) -> BTreeMap<String, Option<String>> {
    let at = |i: usize| src.get(i).copied().unwrap_or('\0');
    let mut keys = BTreeMap::new();
    while at(i).is_whitespace() {
        i += 1;
    }
    if at(i) != '{' {
        return keys;
    }
    let mut depth = 0usize;
    while i < src.len() {
        match at(i) {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            '"' => {
                let (name, end) = read_string(src, i);
                i = end;
                let mut j = end + 1;
                while at(j).is_whitespace() {
                    j += 1;
                }
                if depth == 1 && at(j) == ':' {
                    j += 1;
                    while at(j).is_whitespace() {
                        j += 1;
                    }
                    let mut value = None;
                    if at(j) == '"' {
                        let (text, close) = read_string(src, j);
                        let mut k = close + 1;
                        while at(k).is_whitespace() {
                            k += 1;
                        }
                        if matches!(at(k), ',' | '}') {
                            value = Some(text);
                        }
                    }
                    keys.insert(name, value);
                }
            }
            _ => {}
        }
        i += 1;
    }
    keys
}

/// Where `needle` first starts in `src` between `from` and `to`.
fn find(src: &[char], from: usize, to: usize, needle: &str) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    (from..to).find(|&i| src.get(i..).is_some_and(|rest| rest.starts_with(&needle)))
}

/// The crate's `&str` constants whose value could be a code, by name: `const NAME: &str = "value";` on a line of
/// its own.
fn constants(files: &[PathBuf]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for file in files {
        let source = std::fs::read_to_string(file).unwrap_or_default();
        for line in source.lines() {
            let line = line.trim_start();
            let line = line.strip_prefix("pub(crate) ").or_else(|| line.strip_prefix("pub ")).unwrap_or(line);
            let Some(rest) = line.strip_prefix("const ") else { continue };
            let Some((name, value)) = rest.split_once(": &str = \"") else { continue };
            let Some(value) = value.strip_suffix("\";") else { continue };
            if is_code(value) {
                out.insert(name.trim().to_owned(), value.to_owned());
            }
        }
    }
    out
}

/// The identifiers of `src` that name one of `constants`, outside comments, strings and char literals: each one's
/// value, and where it starts and ends.
fn constant_uses(src: &[char], constants: &BTreeMap<String, String>) -> Vec<(String, usize, usize)> {
    let at = |i: usize| src.get(i).copied().unwrap_or('\0');
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < src.len() {
        match at(i) {
            '/' if at(i + 1) == '/' => {
                while i < src.len() && at(i) != '\n' {
                    i += 1;
                }
            }
            '\'' if at(i + 1) == '\\' => {
                i += 2;
                while i < src.len() && at(i) != '\'' {
                    i += 1;
                }
                i += 1;
            }
            '\'' if at(i + 2) == '\'' => i += 3,
            '"' => i = read_string(src, i).1 + 1,
            c if ident(c) => {
                let start = i;
                while ident(at(i)) {
                    i += 1;
                }
                // Not one whose value a method is called on, as `CODE.to_owned()`: a warning's code is the `&str`.
                let mut next = i;
                while at(next).is_whitespace() {
                    next += 1;
                }
                if let Some(value) = constants.get(&text(src, start, i)).filter(|_| matches!(at(next), ',' | ')' | '}'))
                {
                    out.push((value.clone(), start, i - 1));
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// The name of the call whose argument list `src` ends inside: the identifier before its unclosed `(`.
fn enclosing_call(src: &[char]) -> String {
    let mut depth = 0usize;
    let mut i = src.len();
    while i > 0 {
        i -= 1;
        match src.get(i) {
            Some(')') => depth += 1,
            Some('(') if depth == 0 => {
                let end = i;
                while i > 0 && src.get(i - 1).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
                    i -= 1;
                }
                return text(src, i, end);
            }
            Some('(') => depth -= 1,
            _ => {}
        }
    }
    String::new()
}

/// Where the warnings of the crate in `crates/<name>` are raised, test code left out.
fn sites(name: &str) -> Vec<Site> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name).join("src");
    let mut files = Vec::new();
    rust_files(&dir, &mut files);
    let constants = constants(&files);
    let mut out = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap_or_default();
        let src: Vec<char> = source.split("#[cfg(test)]").next().unwrap_or_default().chars().collect();
        let codes = literals(&src).into_iter().filter(|(code, _, _)| is_code(code));
        let uses = constant_uses(&src, &constants).into_iter().map(|(code, start, end)| (code, start, end, true));
        for (code, start, end, constant) in codes.map(|(code, start, end)| (code, start, end, false)).chain(uses) {
            let before = text(&src, 0, start);
            let before = before.trim_end();
            if !(before.ends_with('(') || before.ends_with(',') || before.ends_with("code:")) {
                continue;
            }
            // A constant is also an account kind's id, a milestone's or a character's: it is a code only where a
            // warning is made with it.
            if constant && !before.ends_with("code:") {
                let call = enclosing_call(&before.chars().collect::<Vec<_>>());
                if !(call.contains("warning") || call == "about") {
                    continue;
                }
            }
            let statement_end = (end..src.len()).find(|&i| src.get(i) == Some(&';')).unwrap_or(src.len());
            let statement_start = (0..start).rev().find(|&i| src.get(i) == Some(&';')).unwrap_or(0);
            let data = if before.ends_with("issue_warning(") {
                ["code", "path", "message"].map(|name| (name.to_owned(), None)).into()
            } else {
                let data = find(&src, end, statement_end, "json!(");
                let null = find(&src, end, statement_end, "Value::Null");
                match (data, null) {
                    (Some(d), n) if n.is_none_or(|n| d < n) => json_keys(&src, d + "json!(".len()),
                    (_, Some(_)) => BTreeMap::new(),
                    _ => continue,
                }
            };
            out.push(Site {
                code,
                file: file.display().to_string(),
                keys: data.keys().cloned().collect(),
                values: data.into_iter().filter_map(|(name, value)| Some((name, value?))).collect(),
                account: text(&src, statement_start, statement_end).contains("account: Some("),
            });
        }
    }
    out
}

/// The `{name}`s of an English sentence.
fn placeholders(english: &str) -> BTreeSet<String> {
    english.split('{').skip(1).filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_owned())).collect()
}

/// Whether `text` could be for the warning raised at `site`, judged only by the fields of its `when` whose value the
/// source gives as a literal: each must have the value asked for. A field with no literal value (an expression, or
/// absent from the data) is not judged here; [`fits_with`] decides it for the completeness test, and the argument
/// test checks that every `when` field is in the data.
fn could_fit(text: &WarningText, site: &Site) -> bool {
    text.when.iter().all(|(field, value)| site.values.get(*field).is_none_or(|literal| literal == value))
}

/// Whether `text` is for the warning raised at `site` when the fields of its data that have no literal value have the
/// values `assumed` gives: a field the data does not have never fits.
fn fits_with(text: &WarningText, site: &Site, assumed: &BTreeMap<&str, &str>) -> bool {
    text.when.iter().all(|(field, value)| match site.values.get(*field) {
        Some(literal) => literal == value,
        None => site.keys.contains(*field) && assumed.get(field).is_some_and(|v| v == value),
    })
}

/// Why the warning raised at `site` may have no text among `texts`, if it may. A `when` field whose value the scan
/// can't see is taken as a boolean, and every value it can take needs a text: a field some text asks to have another
/// value is a gap the scan can't rule out, so it is one.
fn uncovered(site: &Site, texts: &[WarningText]) -> Option<String> {
    let candidates: Vec<&WarningText> = texts.iter().filter(|t| t.code == site.code && could_fit(t, site)).collect();
    let mut open: BTreeSet<&str> = BTreeSet::new();
    for text in &candidates {
        for (field, value) in text.when {
            if site.keys.contains(*field) && !site.values.contains_key(*field) {
                if !matches!(*value, "true" | "false") {
                    return Some(format!("its `{field}` has no literal value, and a text asks for `{value}`"));
                }
                open.insert(field);
            }
        }
    }
    let open: Vec<&str> = open.into_iter().collect();
    for n in 0..1u32 << open.len() {
        let assumed: BTreeMap<&str, &str> = open
            .iter()
            .enumerate()
            .map(|(i, field)| (*field, if n & (1 << i) == 0 { "false" } else { "true" }))
            .collect();
        if !candidates.iter().any(|t| fits_with(t, site, &assumed)) {
            return Some(format!("no text when {assumed:?}"));
        }
    }
    None
}

/// How many UK warning codes the scan found when it was last checked. Raise it when the pack raises a new one, and
/// lower it only with a code the pack no longer raises (#129 removed `uk.annuity_mpaa_assumed`); a scan that finds
/// fewer has lost some.
const UK_CODES_FOUND: usize = 37;

/// Each source crate whose warnings have texts, with the texts it owns.
fn owners() -> Vec<(&'static str, &'static [WarningText])> {
    let pack = |id: &str| packs::pack(id).map(|p| p.warning_texts()).unwrap_or_default();
    vec![("core", CORE_WARNING_TEXTS), ("juris-uk", pack("uk")), ("juris-us", pack("us")), ("juris-test", pack("flat"))]
}

#[test]
fn every_uk_warning_code_has_a_text() {
    let codes: BTreeSet<String> =
        sites("juris-uk").into_iter().map(|site| site.code).filter(|code| code.starts_with("uk.")).collect();
    assert!(codes.len() >= UK_CODES_FOUND, "the scan finds every UK warning it found before: {codes:?}");
    let uk = packs::pack("uk").map(|p| p.warning_texts()).unwrap_or_default();
    let missing: Vec<&String> = codes.iter().filter(|code| !uk.iter().any(|t| t.code == *code)).collect();
    assert!(missing.is_empty(), "UK warning codes with no text: {missing:?}");
}

/// How many US warning codes the scan found when it was last checked (#334), on the same terms as
/// [`UK_CODES_FOUND`].
const US_CODES_FOUND: usize = 48;

#[test]
fn every_us_warning_code_has_a_text_for_each_of_its_warnings() {
    let sites: Vec<Site> = sites("juris-us").into_iter().filter(|site| site.code.starts_with("us.")).collect();
    let codes: BTreeSet<&str> = sites.iter().map(|site| site.code.as_str()).collect();
    assert!(codes.len() >= US_CODES_FOUND, "the scan finds every US warning it found before: {codes:?}");
    let us = packs::pack("us").map(|p| p.warning_texts()).unwrap_or_default();
    // A code whose warnings differ in a value of their data that a text's `when` asks for needs a text for each value.
    let missing: BTreeSet<String> = sites
        .iter()
        .filter_map(|site| uncovered(site, us).map(|why| format!("{} at {}: {why}", site.code, site.file)))
        .collect();
    assert!(missing.is_empty(), "US warnings with no text: {missing:#?}");
}

#[test]
fn every_argument_a_text_uses_is_in_its_codes_data() {
    let mut wrong = Vec::new();
    let mut checked = 0;
    for (name, texts) in owners() {
        let mut by_code: BTreeMap<String, Vec<Site>> = BTreeMap::new();
        for site in sites(name) {
            by_code.entry(site.code.clone()).or_default().push(site);
        }
        // Every string literal of the crate's sources: a code the scan can't place, raised through a constant or a
        // helper, is still one of them.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name).join("src");
        let mut files = Vec::new();
        rust_files(&dir, &mut files);
        let mut literals_seen = BTreeSet::new();
        for file in files {
            let source: Vec<char> = std::fs::read_to_string(&file).unwrap_or_default().chars().collect();
            literals_seen.extend(literals(&source).into_iter().map(|(text, _, _)| text));
        }
        for entry in texts {
            checked += 1;
            let named: BTreeSet<String> = entry.args.iter().map(|(name, _)| (*name).to_owned()).collect();
            if placeholders(entry.english) != named {
                wrong.push(format!("{}: the English and the arguments name different things", entry.code));
            }
            if !literals_seen.contains(entry.code) {
                wrong.push(format!("{}: {name} has a text for it but does not have this code", entry.code));
            }
            // The US pack raises some codes through a value (a state's notes on its return), which the scan can't
            // place; that the code is still in its sources is checked above.
            if entry.code.starts_with("uk.") && !by_code.contains_key(entry.code) {
                wrong.push(format!("{}: no UK warning has this code", entry.code));
            }
            let sites = by_code.get(entry.code).map(Vec::as_slice).unwrap_or_default();
            for site in sites.iter().filter(|site| could_fit(entry, site)) {
                for (name, arg) in entry.args {
                    let present = if *arg == TextArg::Account { site.account } else { site.keys.contains(*name) };
                    if !present {
                        wrong.push(format!("{}: `{name}` is not in its data at {}", entry.code, site.file));
                    }
                }
                for (name, _) in entry.when {
                    if !site.keys.contains(*name) {
                        wrong.push(format!("{}: `{name}` is not in its data at {}", entry.code, site.file));
                    }
                }
            }
        }
    }
    assert!(checked > 0, "there are texts to check");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn list_warning_texts_gives_the_core_s_texts_then_the_pack_s() {
    let session = Session::without_store();
    for pack in packs::packs() {
        let listed: WarningTextsOut =
            serde_json::from_value(call(&session, "list_warning_texts", json!({ "pack": pack.id() })).unwrap())
                .unwrap();
        assert_eq!(listed.pack, pack.id());
        let codes: Vec<&str> = listed.texts.iter().map(|t| t.code.as_str()).collect();
        let expected: Vec<&str> = CORE_WARNING_TEXTS.iter().chain(pack.warning_texts()).map(|t| t.code).collect();
        assert_eq!(codes, expected, "{}: the core's, then the pack's", pack.id());
        // Each keeps its `when` and its arguments, so the interface tells a code's texts apart as ops does.
        for (out, text) in listed.texts.iter().zip(CORE_WARNING_TEXTS.iter().chain(pack.warning_texts())) {
            assert_eq!(out.english, text.english);
            assert_eq!(out.when.len(), text.when.len(), "{}", text.code);
            assert_eq!(out.args.len(), text.args.len(), "{}", text.code);
        }
    }
    assert!(packs::pack("uk").is_some_and(|uk| !uk.warning_texts().is_empty()), "a pack's texts are listed");
    let unknown = call(&session, "list_warning_texts", json!({ "pack": "nowhere" })).unwrap_err();
    assert_eq!(unknown.code(), "unknown_pack");
}

/// Each sample household of the UK and flat packs, held in a session of its own, with its scenarios.
fn samples() -> Vec<(Session, String, Vec<String>)> {
    sample::SAMPLES
        .iter()
        .filter(|s| s.pack == "uk" || s.pack == "flat")
        .map(|s| {
            let household = s.household().unwrap();
            let scenarios = household.scenarios.iter().map(|sc| sc.id.clone()).collect();
            let session = Session::without_store();
            session.hold(household).unwrap();
            (session, s.id.to_owned(), scenarios)
        })
        .collect()
}

#[test]
fn project_and_what_if_give_one_shape_with_each_periods_tax_year_and_a_message_from_its_text() {
    let (mut raised, mut with_period) = (0, 0);
    for (session, id, scenarios) in samples() {
        for scenario in scenarios {
            let args = json!({ "household": id, "scenario": scenario, "method": "deterministic" });
            let project: Output = serde_json::from_value(call(&session, "project", args.clone()).unwrap()).unwrap();
            let mut what_if = args.clone();
            what_if["edits"] = json!([]);
            let what_if = call(&session, "what_if", what_if).unwrap();
            let what_if: Vec<OpWarning> = serde_json::from_value(what_if["warnings"].clone()).unwrap();
            assert_eq!(what_if, project.warnings, "{id}/{scenario}: `what_if` with no edits warns as `project` does");
            for w in &project.warnings {
                raised += 1;
                // Every warning a UK or flat run raises has a text that its data fills.
                assert_ne!(w.message, no_description(&w.code), "{id}/{scenario}: {w:?}");
                assert!(!w.message.contains('{'), "{id}/{scenario}: every argument filled: {w:?}");
                match (w.period, &w.tax_year) {
                    (Some(period), Some(year)) => {
                        with_period += 1;
                        let of_period = project.periods.get(period).map(|p| (p.tax_year, p.label.as_str()));
                        assert_eq!(of_period, Some((year.tax_year, year.label.as_str())), "{id}/{scenario}: {w:?}");
                    }
                    (None, None) => {}
                    _ => panic!("{id}/{scenario}: a tax year whenever there is a period, and only then: {w:?}"),
                }
            }
        }
    }
    assert!(raised > 0 && with_period > 0, "the runs raise warnings, some in a period");
}

#[test]
fn a_saved_households_notes_are_in_the_results_own_warnings_and_its_row_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let store = retirecraft_store::Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    // As many snapshots as are kept, the oldest a folder: the save makes one more, and the oldest can't be removed.
    let history = dir.path().join(".history").join(sample::ID);
    std::fs::create_dir_all(history.join("0000000001-1.yaml")).unwrap();
    for n in 2..=retirecraft_store::HISTORY_KEPT {
        std::fs::write(history.join(format!("{n:010}-1.yaml")), "old").unwrap();
    }
    let session = Session::new(store);
    call(&session, "rename_household", json!({ "household": sample::ID, "name": "Renamed" })).unwrap();
    let saved = call(&session, "save", json!({})).unwrap();
    let row = &saved["saved"][0];
    assert_eq!(row["household"], sample::ID);
    assert!(row.get("warnings").is_none(), "the saved row has no warnings of its own: {saved}");
    let warnings: Vec<OpWarning> = serde_json::from_value(saved["warnings"].clone()).unwrap();
    let note = warnings.iter().find(|w| w.code == "snapshot_not_removed");
    let data = note.and_then(|w| w.data.clone()).unwrap_or_default();
    assert_eq!(data["household"], sample::ID, "{saved}");
    let file = data["file"].as_str().unwrap_or_default();
    assert!(file.starts_with(".history/") && file.ends_with("0000000001-1.yaml"), "relative to the data root: {file}");
    assert!(!note.is_some_and(|w| w.message.contains(&*dir.path().to_string_lossy())), "{saved}");
}
