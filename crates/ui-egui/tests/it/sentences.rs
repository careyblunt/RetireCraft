//! The warning catalogue (docs/07 §11.7 C8, gap 34, #165): every UK warning code has a sentence, and every argument a
//! sentence uses is in that code's data.
//!
//! The UK pack names its warning codes as literals where it raises them; it has no list of them. So the codes and their
//! data are read from the sources of the core and the packs: a code is a string literal passed to a call or given as a
//! `code:`, whose statement goes on to give its data as `json!(...)` (whose keys are the data's names) or
//! `Value::Null` (no data), or that `issue_warning` wraps (an Issue's code, path and message). A new UK warning raised
//! this way is found without a list to keep.

use crate::QUICK_PATHS;
use retirecraft_money::Style;
use retirecraft_ops::households::GET_HOUSEHOLD;
use retirecraft_ops::pack_lists::LIST_TARGETS;
use retirecraft_ops::project::{self, Output};
use retirecraft_ops::{Session, sample};
use retirecraft_ui::format::money;
use retirecraft_ui::screens::data::{HouseholdResult, TargetsResult};
use retirecraft_ui::sentences::{Arg, Context, Raised, SENTENCES, sentence};
use retirecraft_ui::shell::results::read;
use retirecraft_ui::shell::warnings::ShellWarning;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// One place a warning is raised.
#[derive(Debug)]
struct Site {
    code: String,
    file: String,
    /// The names of its data.
    keys: BTreeSet<String>,
    /// Whether it names the account it concerns.
    account: bool,
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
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

/// The names of the object `json!(` opens at `i`; none for anything else.
fn json_keys(src: &[char], mut i: usize) -> BTreeSet<String> {
    let at = |i: usize| src.get(i).copied().unwrap_or('\0');
    let mut keys = BTreeSet::new();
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
                    keys.insert(name);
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

/// Where the warnings of the crate in `crates/<name>` are raised, test code left out.
fn sites(name: &str) -> Vec<Site> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name).join("src");
    let mut files = Vec::new();
    rust_files(&dir, &mut files);
    let mut out = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap_or_default();
        let src: Vec<char> = source.split("#[cfg(test)]").next().unwrap_or_default().chars().collect();
        for (code, start, end) in literals(&src) {
            if !is_code(&code) {
                continue;
            }
            let before = text(&src, 0, start);
            let before = before.trim_end();
            if !(before.ends_with('(') || before.ends_with(',') || before.ends_with("code:")) {
                continue;
            }
            let statement_end = (end..src.len()).find(|&i| src.get(i) == Some(&';')).unwrap_or(src.len());
            let statement_start = (0..start).rev().find(|&i| src.get(i) == Some(&';')).unwrap_or(0);
            let keys = if before.ends_with("issue_warning(") {
                ["code", "path", "message"].map(str::to_owned).into()
            } else {
                let data = find(&src, end, statement_end, "json!(");
                let null = find(&src, end, statement_end, "Value::Null");
                match (data, null) {
                    (Some(d), n) if n.is_none_or(|n| d < n) => json_keys(&src, d + "json!(".len()),
                    (_, Some(_)) => BTreeSet::new(),
                    _ => continue,
                }
            };
            out.push(Site {
                code,
                file: file.display().to_string(),
                keys,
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

/// How many UK warning codes the scan found when it was last checked. Raise it when the pack raises a new one, and
/// lower it only with a code the pack no longer raises (#129 removed `uk.annuity_mpaa_assumed`); a scan that finds
/// fewer has lost some.
const UK_CODES_FOUND: usize = 32;

#[test]
fn every_uk_warning_code_has_a_sentence() {
    let codes: BTreeSet<String> =
        sites("juris-uk").into_iter().map(|site| site.code).filter(|code| code.starts_with("uk.")).collect();
    assert!(codes.len() >= UK_CODES_FOUND, "the scan finds every UK warning it found before: {codes:?}");
    let missing: Vec<&String> = codes.iter().filter(|code| !SENTENCES.iter().any(|s| s.code == *code)).collect();
    assert!(missing.is_empty(), "UK warning codes with no sentence: {missing:?}");
}

#[test]
fn every_argument_a_sentence_uses_is_in_its_codes_data() {
    let mut by_code: BTreeMap<String, Vec<Site>> = BTreeMap::new();
    for name in ["core", "juris-uk", "juris-us", "juris-test"] {
        for site in sites(name) {
            by_code.entry(site.code.clone()).or_default().push(site);
        }
    }
    // Every string literal of those sources: a code the scan can't place, raised through a constant or a helper, is
    // still one of them.
    let mut literals_seen = BTreeSet::new();
    for name in ["core", "juris-uk", "juris-us", "juris-test"] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name).join("src");
        let mut files = Vec::new();
        rust_files(&dir, &mut files);
        for file in files {
            let source: Vec<char> = std::fs::read_to_string(&file).unwrap_or_default().chars().collect();
            literals_seen.extend(literals(&source).into_iter().map(|(text, _, _)| text));
        }
    }
    let mut wrong = Vec::new();
    for entry in SENTENCES {
        let named: BTreeSet<String> = entry.args.iter().map(|(name, _)| (*name).to_owned()).collect();
        if placeholders(entry.english) != named {
            wrong.push(format!("{}: the English and the arguments name different things", entry.code));
        }
        let found = by_code.get(entry.code).map(Vec::as_slice).unwrap_or_default();
        if !literals_seen.contains(entry.code) {
            wrong.push(format!("{}: neither the core nor a pack has this code", entry.code));
        }
        if entry.code.starts_with("uk.") && found.is_empty() {
            wrong.push(format!("{}: no UK warning has this code", entry.code));
        }
        for site in found {
            for (name, arg) in entry.args {
                let present = if *arg == Arg::Account { site.account } else { site.keys.contains(*name) };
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
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Data of the shape each of `args` takes, with the values `when` asks for: a list where it asks for several.
fn data_for(args: &[(&str, Arg)], when: &[(&str, &str)]) -> Value {
    let mut data = Map::new();
    for (name, arg) in args {
        let value = match arg {
            Arg::Money | Arg::Exact => json!(1234.5),
            Arg::Count => json!(3),
            Arg::Year => json!(2030),
            Arg::Month => json!({ "year": 2030, "month": 4 }),
            Arg::Text | Arg::Message | Arg::Name | Arg::Target => json!("item"),
            Arg::Account => continue,
        };
        data.insert((*name).to_owned(), value);
    }
    for (name, value) in when {
        let value = match *value {
            "true" => json!(true),
            "false" => json!(false),
            text => match data.get(*name) {
                Some(Value::String(first)) => json!([first, text]),
                _ => json!(text),
            },
        };
        data.insert((*name).to_owned(), value);
    }
    Value::Object(data)
}

/// A context that names everything [`data_for`] gives.
fn named() -> Context {
    Context {
        currency: Some("GBP".to_owned()),
        tax_years: [(2030, "the 2030 tax year".to_owned())].into(),
        names: [("item", "Item"), ("pot", "Pot")].map(|(id, name)| (id.to_owned(), name.to_owned())).into(),
        targets: [("item".to_owned(), "Target".to_owned())].into(),
    }
}

#[test]
fn a_sentence_fills_every_argument_and_one_short_of_an_argument_is_not_used() {
    let context = named();
    for entry in SENTENCES {
        let data = data_for(entry.args, entry.when);
        let raised = Raised { code: entry.code, data: &data, account: Some("pot"), context: &context };
        let text = sentence(&raised).unwrap_or_default();
        assert!(!text.is_empty() && !text.contains('{'), "{}: every argument filled: {text}", entry.code);
        if let Some((name, _)) = entry.args.iter().find(|(_, arg)| *arg != Arg::Account) {
            let mut short = data.clone();
            short.as_object_mut().map(|map| map.remove(*name));
            let raised = Raised { data: &short, ..raised };
            assert_eq!(sentence(&raised), None, "{}: no sentence without `{name}`", entry.code);
        }
    }
}

/// The households to run: the UK test household and the built-in UK and flat samples, each in a session of its own.
fn households() -> Vec<(Session, String)> {
    let mut out = vec![(crate::uk::session(None), crate::uk::ID.to_owned())];
    for s in sample::SAMPLES.iter().filter(|s| s.pack == "uk" || s.pack == "flat") {
        let session = Session::without_store();
        let held = s.household().and_then(|h| session.hold(h));
        assert!(held.is_ok(), "{}: {held:?}", s.id);
        out.push((session, s.id.to_owned()));
    }
    out
}

#[test]
fn every_warning_a_run_of_the_uk_and_flat_households_raises_has_a_sentence() {
    // Real data, not the shapes the scan reads: each warning's own values, `when` fields and names.
    let (mut raised, mut missing) = (0, Vec::new());
    for (session, id) in households() {
        let household = retirecraft_ops::call(&session, GET_HOUSEHOLD, json!({ "household": id }))
            .and_then(read::<HouseholdResult>)
            .map(|r| r.household);
        assert!(household.is_ok(), "{id}: {household:?}");
        let Ok(household) = household else { continue };
        for scenario in &household.scenarios {
            let of = json!({ "household": id, "scenario": scenario.id });
            // The warnings come from the single path and the figures, so few paths raise the same ones.
            let run = json!({ "household": id, "scenario": scenario.id, "paths": QUICK_PATHS });
            let output = retirecraft_ops::call(&session, project::NAME, run).and_then(read::<Output>);
            assert!(output.is_ok(), "{id}/{}: {output:?}", scenario.id);
            let Ok(output) = output else { continue };
            let mut context = Context::of_output(&output);
            context.add_names(&household);
            if let Ok(listed) = retirecraft_ops::call(&session, LIST_TARGETS, of).and_then(read::<TargetsResult>) {
                context.add_targets(&listed.targets);
            }
            for w in &output.warnings {
                raised += 1;
                let said = sentence(&Raised {
                    code: &w.code,
                    data: &w.data,
                    account: w.account.as_deref(),
                    context: &context,
                });
                if said.is_none() {
                    missing.push(format!("{id}/{}: {} {}", scenario.id, w.code, w.data));
                }
            }
        }
    }
    assert!(raised > 0, "the runs raise warnings to check");
    assert!(missing.is_empty(), "warnings with no sentence: {missing:#?}");
}

#[test]
fn the_panel_gives_the_sentence_then_where_it_applies_then_the_code() {
    let warning = ShellWarning {
        code: "uk.no_relief_after_75".to_owned(),
        issue: false,
        tax_year: Some((2030, "the 2030 tax year".to_owned())),
        person: None,
        account: Some("pot".to_owned()),
        path: None,
        data: json!({ "unrelieved": 1500.0 }),
    };
    let context = named();
    let said = sentence(&Raised { code: &warning.code, data: &warning.data, account: None, context: &context });
    let said = said.unwrap_or_default();
    let text = warning.text(&context);
    let (year, code) = (text.find("the 2030 tax year"), text.rfind(&warning.code));
    assert!(!said.is_empty() && text.starts_with(&said), "the sentence first: {text}");
    assert!(year.is_some_and(|y| y > said.len()) && code > year, "then where, then the code: {text}");
}

#[test]
fn money_is_written_in_the_households_currency() {
    let data = json!({ "unrelieved": 1500.0 });
    let words = |context: &Context| {
        sentence(&Raised { code: "uk.no_relief_after_75", data: &data, account: None, context }).unwrap_or_default()
    };
    let pounds = words(&named());
    let none = words(&Context { currency: None, ..named() });
    assert!(pounds.contains(&money("GBP", 1500.0, Style::NoMinor)), "{pounds}");
    assert_ne!(pounds, none, "the currency changes how the amount is written");
}

#[test]
fn a_code_with_no_sentence_is_said_in_a_sentence_that_says_so_with_its_code_and_data_in_the_details() {
    let code = "made_up.not_in_the_catalogue";
    let warning = ShellWarning {
        code: code.to_owned(),
        issue: false,
        tax_year: None,
        person: None,
        account: None,
        path: None,
        data: json!({ "amount": 1200.0 }),
    };
    let said = warning.said(&named());
    assert!(!said.sentence.trim().is_empty(), "a sentence, not a blank");
    assert!(!said.sentence.contains(code), "the code is not the sentence: {said:?}");
    assert!(
        said.details.contains(code) && said.details.contains("1200"),
        "its code and data are in the details: {said:?}"
    );
    // A screen's warning with no sentence and no message is said the same way.
    let raised = Raised { code, data: &Value::Null, account: None, context: &named() };
    let screen = retirecraft_ui::sentences::said(&raised, Some(""), Vec::new());
    assert_eq!(screen.sentence, said.sentence, "every place says it the same way");
    assert!(screen.details.contains(code), "{screen:?}");
    // A code the catalogue has, whose tax year's label could not be read, is not said to have no description; and its
    // message from ops, its code in words, is not taken for a sentence.
    let known = "uk.scottish_bands_not_published";
    let data = json!({ "from_tax_year": 2027 });
    let raised = Raised { code: known, data: &data, account: None, context: &Context::default() };
    let unfilled = retirecraft_ui::sentences::said(&raised, Some(&known.replace('_', " ")), Vec::new());
    assert_ne!(unfilled.sentence, said.sentence, "not said to have no description: {unfilled:?}");
    assert!(!unfilled.sentence.contains("scottish bands"), "the code in words is not a sentence: {unfilled:?}");
}
