//! The scan for user-facing text that skipped the translation system (docs/07 §12.2, R14; AGENTS.md rule 16).
//!
//! Every string literal in `src/`, and in `crates/ui-egui/src`, that holds a letter must be the English key of a call of `tr`, `trf` or `trn` (its first
//! argument; the two forms after the count of `trn`), the argument of a macro that reads a build-time value (`env!`, `include!`), the name of
//! a `trf` placeholder, or one of the names in [`NOT_TEXT`]: file names, option names and the other words no person is meant
//! to read as the app's own text. The scan stops at a `#[cfg(test)] mod`, so test modules go last in a file.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The literals that are not text for people. Adding one is a claim a reviewer can check.
const NOT_TEXT: &[&str] = &[
    // The id of the event "Stop saving from" holds (crates/ui-egui/src/screens/stop_saving.rs, #558).
    "stop_saving",
    // The app's name and its ids.
    "RetireCraft",
    "retirecraft",
    // The part of the name the rail's banner writes in the accent.
    "Craft",
    // The names of craft-ui's icons that the rail's rows show.
    "home",
    "layers",
    "folder",
    "droplet",
    "flag",
    "calendar",
    "list",
    "compass",
    "gauge",
    "adjustments",
    // The icon of Start's sample panel (crates/ui-egui/src/shell/view.rs).
    "play",
    // The icons of the Create form's step panels (crates/ui-egui/src/shell/create_view.rs).
    "star",
    "sun",
    // The icon of the Accounts hub's "Record a balance" tile (crates/ui-egui/src/screens/balance_task_view.rs).
    "chart_line",
    // The icon of the Events hub's "Add a period of extra income" tile (crates/ui-egui/src/screens/event_task_view.rs,
    // #505).
    "clock",
    // The icon of the Events hub's "Sell a property" tile (crates/ui-egui/src/screens/event_task_view.rs, #506).
    "swap_horizontal",
    // The icon of Spending's "Set the spending rule" tile (crates/ui-egui/src/screens/rule_task_view.rs).
    "funnel",
    // The names of craft-ui's icons that the flat buttons show (crates/ui-egui/src/flat.rs).
    "save",
    "undo",
    "redo",
    "warning",
    "toggle_left",
    "toggle_right",
    "plus",
    "trash",
    "close",
    "copy",
    "pencil",
    "refresh",
    "reset",
    "arrow_up",
    "arrow_down",
    "open",
    "folder_open",
    "check",
    "search",
    "chevron_right",
    "chevron_down",
    "grid",
    "eye",
    // The id of the content buttons' custom button variant (#387).
    "retirecraft.content-button",
    // The keys the Withdrawals hub keeps its tile grid, its fold and its task's fields under (crates/ui-egui/src/screens/
    // withdrawals_view.rs and withdrawals_tasks_view.rs, #559): ids and key patterns, not words.
    "retirecraft.withdrawals.tiles",
    "withdrawals_about_phases",
    "{prefix}/new",
    "{prefix}/c",
    "{prefix}/c{i}",
    "a:{id}",
    "k:{kind}",
    // The command line and the environment.
    "--screenshot",
    "RETIRECRAFT_LANG",
    "RETIRECRAFT_REGION",
    "RETIRECRAFT_THEME",
    // Turns the charts' fill patterns on or off for a run (#556).
    "RETIRECRAFT_PATTERNS",
    // Region tags the region help gives as examples (#563): codes, not words.
    "en-GB",
    "en-US",
    "RETIRECRAFT_START_VIEW",
    "RETIRECRAFT_SAMPLE",
    "RETIRECRAFT_WHAT_IF",
    "RETIRECRAFT_WARNINGS",
    "RETIRECRAFT_FORM",
    "RETIRECRAFT_SCROLL_TO",
    "RETIRECRAFT_FOLDS",
    // The data folder the window reads households from (#389).
    "RETIRECRAFT_DATA_DIR",
    "RETIRECRAFT_SCREENSHOT_DATA_DIR",
    "--data-dir",
    // The command that starts the MCP server, which the Settings screen quotes.
    "retirecraft-cli mcp --automation-read-root <folder> --automation-write-root <folder>",
    // The values those variables and `config.toml` take: the views' keys, the themes, a setting that follows the system.
    "start",
    "overview",
    "uncertainty",
    "cashflow",
    "networth",
    "taxyear",
    "timeline",
    "events",
    "accounts",
    "homedebts",
    "income",
    "scenarios",
    "withdrawals",
    "expenses",
    "spendingrule",
    "figures",
    "settings",
    "light",
    "dark",
    "system",
    "auto",
    // The values of `RETIRECRAFT_WHAT_IF`, `RETIRECRAFT_WARNINGS` and `RETIRECRAFT_FOLDS`, and the forms' keys
    // `RETIRECRAFT_FORM` takes.
    "on",
    "off",
    "open",
    "closed",
    "new-household",
    "new-account",
    "change-account",
    "record-balance",
    "change-contributions",
    "new-property",
    "change-property",
    "new-debt",
    "record-value",
    "new-person",
    "change-household",
    "change-pension-income",
    "new-income",
    "change-income",
    "new-annuity",
    "new-expense",
    "set-spending-rule",
    "set-spending-guardrail",
    "change-search",
    "new-move",
    "copy-plan",
    "change-plan-dates",
    "change-plan-figures",
    "change-plan-rules",
    "try-a-change",
    "try-a-change-stop",
    "new-phase",
    "new-conversion",
    "new-payment-out",
    "new-payment-in",
    "new-property-purchase",
    "new-property-sale",
    "new-early-repayment",
    "new-extra-spending",
    "new-extra-income",
    "new-event",
    "new-effect",
    "change-shared-event",
    // The keys under which the folded sections' open state is remembered, and their ids (#344).
    "retirecraft.assumptions_used_open",
    "retirecraft.figures_used_open",
    "assumptions_used",
    "figures_used",
    // The ids of the Tax year inspector's two folds (#560).
    "tax_line_by_line",
    "about_tax_year",
    // The id of the contributions task's "About contributions" fold (#480).
    "about_contributions",
    // The id of Uncertainty's "About this chart" fold (#561).
    "about_depletion",
    // The id of Overview's "Paths still paying" "About this chart" fold (#664).
    "about_paths_still_paying",
    // The id of Uncertainty's "About the simulated paths" fold (#667).
    "about_paths",
    // The name of the `{when}` argument of the first-short readout (#665).
    "when",
    // The name of the `{year}` argument of the sampled-paths summary (#667).
    "year",
    // The id of Uncertainty's "About these comparisons" fold (#641).
    "about_contrast",
    // The ids of the Plans hub's folds (#558): the assumptions table, and what the survivor share is.
    "plans_assumptions",
    "plan_survivor_about",
    // The id of the rail rows' custom button variant (#386).
    "retirecraft.rail-row",
    // The ids of the hub's tile grid and of a task screen's parts (#455).
    "retirecraft.income.tiles",
    // The key the Income hub's income by year keeps its view under (#539).
    "retirecraft.income.by_year",
    "retirecraft.accounts.tiles",
    "retirecraft.homedebts.tiles",
    "retirecraft.spending.tiles",
    "retirecraft.events.tiles",
    "retirecraft.plans.tiles",
    // The keys of the Plans tasks' fields, under the task's own prefix, and the path of the figure the Advanced fold leaves
    // above it (#558).
    "{prefix}/p{}",
    "{prefix}/r",
    "plan_figure_sources",
    "returns.moderate",
    "retirecraft.spending.rule.tiles",
    // The id of the Home and debts hub's chart of what is owed on each debt (#481).
    "retirecraft.homedebts.owed",
    "tile-heights",
    "retirecraft.task.heading",
    "retirecraft.task.top",
    "retirecraft.task.discard",
    "retirecraft.leaving.drops",
    "retirecraft.leaving.unsaved",
    // The id the Events task "Change a shared event in this plan" keeps its questions under (#507).
    "retirecraft.events.override.ask",
    // The key the Events hub keeps its table's "About this chart" fold under (#510).
    "retirecraft.events.table",
    // Why the tile grid discards a frame: for egui's debugging, never shown (#465 review).
    "the task tiles' row heights changed",
    // The key the results screens' key-figure tiles keep their row heights under, and why a frame is discarded when
    // they change: for egui's debugging, never shown (#561).
    "key-figure-heights",
    "the key-figure tiles' row heights changed",
    // The Settings tab's panels (#563): their icons, the key their row heights are kept under, why a frame is
    // discarded when they change, and the id of the agents' fold.
    "globe",
    "palette",
    "sparkles",
    "settings-panel-heights",
    "the settings panels' row heights changed",
    "settings_agents",
    // The Create form (#391): the paths of its inputs, as `create_household`'s issues name them, the names in its
    // arguments, and the codes of the issues it says in a sentence.
    ".pack.",
    "].person.",
    "as_of",
    "assumption_source_mismatch",
    "assumptions",
    "birth",
    "birth_years",
    "correlation",
    "currency",
    "date_invalid",
    "dependants",
    "dependants[{i}].birth",
    "dependants[{i}].name",
    "dependants[{i}].relationship",
    "field_not_applicable",
    "figures_year",
    "inflation",
    "jurisdiction.pack",
    "jurisdiction.region",
    "life_expectancy_age",
    "marriage_allowance_needs_a_couple",
    "marriage_allowance_unknown_person",
    "missing_field",
    "month_invalid",
    "people",
    "people[",
    "people[{i}].birth",
    "people[{i}].name",
    "people[{i}].pack",
    "people[{i}].pack.{f}",
    "people[{i}].pack.{name}",
    "people[{i}].pack.{}",
    "region",
    "relationship",
    "retirement",
    "retirement_before_birth",
    "returns",
    "scenario.assumptions.",
    "scenario.assumptions.sources.",
    "scenario.assumptions.{}",
    "scenario.name",
    "scenario.pack",
    "scenario.pack.{f}",
    "scenario.pack.{name}",
    "scenario.pack.{}",
    "scenario.people",
    "scenario.people.",
    "scenario.people[{i}].life_expectancy_age",
    "scenario.people[{i}].retirement",
    "scenario.people[{i}].{tail}",
    "source",
    "sources",
    "unknown_currency",
    "unknown_person",
    "unknown_region",
    "volatility",
    // The Create form (#391): the stored forms it sends (an assumption's source, a correlation, `describe_pack`'s
    // deterministic rate), and the icon of its Back button.
    "Arithmetic",
    "Cited",
    "Entered",
    "NotEntered",
    "Uniform",
    "chevron_left",
    // The Create form (#391): the mark its fields keep what is typed under; and a warning's message, which the shell
    // says when a household is created.
    ".pack/",
    "create",
    "message",
    // The Create form (#391): the controls the focus moves to after an add or a remove, and its step heading's id.
    "create/add-person",
    "create/add-dependant",
    "people[1].name",
    "dependants[{}].name",
    "retirecraft.create.step-heading",
    // The Create form (#391): the empty child at its top that the area is brought back to, and the keys of the fields
    // filled again after an edit moves what they stand for.
    "retirecraft.create.top",
    "scenario.people[",
    "dependants[",
    ".life_expectancy_age",
    // The frame a screen's heading first asked for the focus in, kept under its id (#391).
    "focus-since",
    // The keys of the shell's slots.
    "rail",
    "top",
    "warnings",
    // The file beside a screenshot, and the developer's dump of its accessibility tree.
    "a11y.txt",
    // The generated catalogue module, after `OUT_DIR`.
    "/craft_i18n.rs",
    // The extension of a picture, and the names of the C locale in a region setting.
    "png",
    "c",
    "posix",
    // The words of the developer's dump of the accessibility tree.
    "selected",
    "disabled",
    "focused",
    "level",
    "value",
    // The operations' JSON (crates/ops): argument names, the kinds and comparisons of a pack's fields, and the stable
    // codes of errors and warnings, which the screen turns into words.
    "household",
    "scenario",
    "scenario_pack",
    "pack",
    "edits",
    "changed",
    "op",
    "args",
    "id",
    "from",
    "name",
    "method",
    "confirm",
    // The ids of the packs the window offers (#164).
    "uk",
    "us",
    "flat",
    // The start of a removal's operation name, which previews without `confirm`; the id a kept what-if gets.
    "remove_",
    "what-if",
    "rate",
    // The kind `project` gives a scenario field that names one of the household's people (#434).
    "person",
    "invalid_plan",
    "household_not_found",
    "scenario_not_found",
    "unknown_pack",
    "pack_refused",
    "depleted",
    // The end of each pack's code for its tax-on-pay warning, which the Overview and Cash and tax pick out (#608).
    ".pay_tax_not_modelled",
    "stopped",
    "internal",
    // The other codes of the operations' errors that the shell says in a sentence (#280).
    "no_data_root",
    "nothing_to_undo",
    "nothing_to_redo",
    // Start's list (#389): the warning of a file that does not read, the data name of its error's code, and the codes
    // whose reason Start says in a sentence.
    "household_unreadable",
    "code",
    "newer_schema",
    "store",
    // The codes of `save`'s warnings that something was not saved, as against a note of what failed after a save (#110).
    "household_not_saved",
    "figures_not_saved",
    // The codes of `save`'s notes after a save that worked, and their data's `file`, which the shell says in words.
    "snapshot_not_removed",
    "staging_not_swept",
    "file",
    // Start's Delete (#390): the preview's warning of unsaved changes, which the question says in its own words, the
    // delete's warning that the snapshots stayed behind, which the shell says in a sentence, and the argument that loses
    // the unsaved changes.
    "unsaved_changes",
    "history_not_trashed",
    "discard_unsaved",
    // The keys of `compare`'s results, which the Scenarios screen names in words, and the start of the codes of the
    // warnings about moves between regions; the codes of the warnings that set a conversion aside, and the field that
    // says which.
    "end_net_worth",
    "lifetime_income",
    "lifetime_spending",
    "lifetime_tax",
    "converted_total",
    "conversion_tax_total",
    "shortfall_total",
    "success_rate",
    "cut_share",
    "move",
    "conversion",
    "conversion_not_allowed",
    "conversion_refused",
    "conversion_unresolved",
    "conversion_outside_plan",
    "conversion_ends_before_start",
    // The core's warnings that it set a spending rule aside, the `reason` key of their data and its values, which the
    // Spending screen turns into words (#161).
    "spending_rule_nothing_to_cut",
    "spending_rule_invalid",
    "spending_rule_not_reached",
    "reason",
    "release_on_the_wrong_side",
    "restore",
    "values",
    "no_planned_withdrawal_at_reference",
    // The reason a spending rule was set aside when an assumption its reference path needs is not entered (#401).
    "assumption_not_entered",
    // The prefix of the id the core gives a survivor's continuation of a stream (#508).
    "survivor-",
    // The prefix of the id the core gives an annuity bought in the run, and the suffixes of its guaranteed period and
    // its survivor's share (#539).
    "annuity.",
    ".guarantee",
    ".survivor",
];

/// A string literal and where it stands.
struct Literal {
    text: String,
    line: usize,
    /// The English key of a `tr`, `trf` or `trn` call: its first argument (the two forms after the count, for `trn`).
    translated: bool,
    /// The argument of a macro that reads a build-time value (`env!`, `include!`, `include_str!`).
    build_time: bool,
    /// The name of a `{placeholder}`: the first element of a pair in the list that is the second argument of `trf`, or
    /// in the list of arguments of an entry of the warning catalogue.
    placeholder: bool,
    /// A warning code, or a name or value of a warning's data, in an entry of a warning catalogue written in the
    /// scanned sources: the first argument of `warning_sentence` and `warning_sentence_when`, and both elements of each
    /// pair in the second argument of `warning_sentence_when`. The core's and the packs' warning texts are outside the
    /// scan; `language.rs` counts their English as keys (#110).
    code: bool,
}

impl Literal {
    /// Text that no translation call or build-time macro stands behind.
    fn loose(&self) -> bool {
        !self.translated && !self.build_time && !self.placeholder && !self.code
    }
}

/// The calls that make an entry of the warning catalogue, with the argument that is its English and the one that is
/// its list of arguments.
const CATALOGUE_ENTRIES: &[(&str, usize, usize)] = &[("warning_sentence", 1, 2), ("warning_sentence_when", 2, 3)];

/// Whether `text` has the shape of a stable code or a data name: lowercase letters, digits, `_` and `.` only.
fn looks_like_code(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

/// An open `(`, `[` or `{`: the call it belongs to (empty when none) and the argument it is on.
struct Frame {
    open: char,
    name: String,
    arg: usize,
}

/// The string literals of a source file, up to its test module.
fn literals(source: &str) -> Vec<Literal> {
    let chars: Vec<char> = source.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let (mut found, mut frames, mut line, mut i) = (Vec::new(), Vec::<Frame>::new(), 1, 0);
    while i < chars.len() {
        let c = at(i);
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if at(i + 1) == '/' => {
                while i < chars.len() && at(i) != '\n' {
                    i += 1;
                }
            }
            '/' if at(i + 1) == '*' => {
                // Comments do not nest in the sources this scans.
                while i < chars.len() && !(at(i) == '*' && at(i + 1) == '/') {
                    line += usize::from(at(i) == '\n');
                    i += 1;
                }
                i += 2;
            }
            '#' if at(i + 1) == '[' || (at(i + 1) == '!' && at(i + 2) == '[') => {
                if starts_test_module(&chars, i) {
                    break;
                }
                // An attribute holds no text for people: skip to its closing bracket.
                let (mut depth, mut opened) = (0, false);
                while i < chars.len() {
                    match at(i) {
                        '[' => {
                            depth += 1;
                            opened = true;
                        }
                        ']' => depth -= 1,
                        '"' => {
                            i += 1;
                            while i < chars.len() && at(i) != '"' {
                                i += if at(i) == '\\' { 2 } else { 1 };
                            }
                        }
                        '\n' => line += 1,
                        _ => {}
                    }
                    i += 1;
                    if opened && depth == 0 {
                        break;
                    }
                }
            }
            '\'' => {
                // A character literal, or a lifetime.
                if at(i + 1) == '\\' {
                    i += 2;
                    while i < chars.len() && at(i) != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if at(i + 2) == '\'' {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            '"' | 'r' | 'b' if starts_string(&chars, i) => {
                let (text, end, lines) = read_string(&chars, i);
                found.push(classify(&frames, text, line));
                line += lines;
                i = end;
            }
            '(' | '[' | '{' => {
                let (name, start) = identifier_before(&chars, i);
                let method = start > 0 && chars.get(start - 1) == Some(&'.');
                let name = if c == '(' && !method { name } else { String::new() };
                frames.push(Frame { open: c, name, arg: 0 });
                i += 1;
            }
            ')' | ']' | '}' => {
                frames.pop();
                i += 1;
            }
            ',' => {
                if let Some(top) = frames.last_mut() {
                    top.arg += 1;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    found
}

/// Where a literal stands, from the calls around it.
fn classify(frames: &[Frame], text: String, line: usize) -> Literal {
    let mut lit = Literal { text, line, translated: false, build_time: false, placeholder: false, code: false };
    let Some(top) = frames.last() else { return lit };
    if top.open == '(' {
        let entry = CATALOGUE_ENTRIES.iter().find(|(name, _, _)| *name == top.name);
        match top.name.as_str() {
            "tr" | "trf" => lit.translated = top.arg == 0,
            "trn" => lit.translated = matches!(top.arg, 1 | 2),
            "env" | "include" | "include_str" => lit.build_time = true,
            // An entry of the warning catalogue: `warning_sentence("code", "English", &[("name", Arg::Money)])`.
            _ if entry.is_some() => {
                lit.code = top.arg == 0 && looks_like_code(&lit.text);
                lit.translated = entry.is_some_and(|(_, english, _)| top.arg == *english);
            }
            // A pair of a list in a call: the second argument of `trf`, `trf("…", &[("name", value)])`; the arguments
            // of a catalogue entry; or the `when` of `warning_sentence_when`, `&[("reason", "values")]`.
            "" => {
                let n = frames.len();
                if let (Some(list), Some(call)) =
                    (n.checked_sub(2).and_then(|k| frames.get(k)), n.checked_sub(3).and_then(|k| frames.get(k)))
                    && list.open == '['
                {
                    let args = CATALOGUE_ENTRIES.iter().any(|(name, _, args)| call.name == *name && call.arg == *args);
                    lit.placeholder = top.arg == 0 && ((call.name == "trf" && call.arg == 1) || args);
                    lit.code = call.name == "warning_sentence_when" && call.arg == 1 && looks_like_code(&lit.text);
                }
            }
            _ => {}
        }
    }
    lit
}

/// Whether the attribute at `i` is `#[cfg(test)]` on a module: the one place the scan stops. On any other item the
/// code after it is scanned like the rest.
fn starts_test_module(chars: &[char], i: usize) -> bool {
    const ATTRIBUTE: &str = "#[cfg(test)]";
    let rest: String = chars.iter().skip(i).take(ATTRIBUTE.len() + 24).collect();
    let Some(after) = rest.strip_prefix(ATTRIBUTE) else { return false };
    let after = after.trim_start();
    let after = after.strip_prefix("pub").map_or(after, str::trim_start);
    after.starts_with("mod ")
}

/// The identifier that ends just before `i` (past the `!` of a macro call), and where it starts.
fn identifier_before(chars: &[char], i: usize) -> (String, usize) {
    let mut end = i;
    if end > 0 && chars.get(end - 1) == Some(&'!') {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && chars.get(start - 1).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
        start -= 1;
    }
    (chars.get(start..end).map(|name| name.iter().collect()).unwrap_or_default(), start)
}

/// Whether a string literal starts at `i`: `"`, `r"`, `r#"`, `b"`, and not an identifier that happens to start with r or b.
fn starts_string(chars: &[char], i: usize) -> bool {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    if i > 0 && chars.get(i - 1).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
        return false;
    }
    match at(i) {
        '"' => true,
        'b' => at(i + 1) == '"' || (at(i + 1) == 'r' && matches!(at(i + 2), '"' | '#')),
        'r' => at(i + 1) == '"' || (at(i + 1) == '#' && matches!(at(i + 2), '"' | '#')),
        _ => false,
    }
}

/// Reads the string literal at `i`: its text, the index after it and the lines it spans.
fn read_string(chars: &[char], mut i: usize) -> (String, usize, usize) {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut raw = false;
    while matches!(at(i), 'b' | 'r') {
        raw |= at(i) == 'r';
        i += 1;
    }
    let mut hashes = 0;
    while at(i) == '#' {
        hashes += 1;
        i += 1;
    }
    i += 1; // the opening quote
    let (mut text, mut lines) = (String::new(), 0);
    while i < chars.len() {
        let c = at(i);
        if c == '"' && (0..hashes).all(|h| at(i + 1 + h) == '#') {
            return (text, i + 1 + hashes, lines);
        }
        if c == '\\' && !raw {
            i += 1;
            match at(i) {
                'n' => text.push('\n'),
                '\n' => {
                    lines += 1;
                    while at(i + 1).is_whitespace() {
                        lines += usize::from(at(i + 1) == '\n');
                        i += 1;
                    }
                }
                other => text.push(other),
            }
        } else {
            lines += usize::from(c == '\n');
            text.push(c);
        }
        i += 1;
    }
    (text, i, lines)
}

/// The `.rs` files under `dir`.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Every literal of the app's `src/` and of the screens' crate, whose words share the app's catalogue, with the file it
/// is in.
fn source_literals() -> Vec<(PathBuf, Literal)> {
    let mut files = Vec::new();
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    rust_files(&app.join("src"), &mut files);
    rust_files(&app.join("../../crates/ui-egui/src"), &mut files);
    assert!(!files.is_empty(), "the scan found no sources");
    files
        .into_iter()
        .flat_map(|file| {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            literals(&text).into_iter().map(|literal| (file.clone(), literal)).collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `text` has a letter outside its `{placeholders}`.
fn has_letters(text: &str) -> bool {
    let mut in_braces = false;
    text.chars().any(|c| match c {
        '{' => {
            in_braces = true;
            false
        }
        '}' => {
            in_braces = false;
            false
        }
        _ => !in_braces && c.is_alphabetic(),
    })
}

#[test]
fn no_user_facing_text_skips_the_translation_system() {
    let loose: Vec<String> = source_literals()
        .into_iter()
        .filter(|(_, l)| l.loose() && has_letters(&l.text) && !NOT_TEXT.contains(&l.text.trim()))
        .map(|(file, l)| format!("{}:{}: {:?}", file.display(), l.line, l.text))
        .collect();
    assert!(loose.is_empty(), "text outside tr, trf and trn:\n{}", loose.join("\n"));
}

#[test]
fn the_scan_sees_text_that_skips_the_translation_system() {
    // The scan must find what it is there to find: a bare label, but not a translated one or an attribute's value.
    let sample = r#"
        #![cfg_attr(windows, windows_subsystem = "windows")]
        fn f() {
            Text::new("Bare label");
            Text::new(tr("Translated label"));
            let n = trn(1, "{n} item", "{n} items");
            let s = trf("Hello {name}", &[("name", &x)]);
            let v = env!("CARGO_PKG_VERSION");
            let c = 'x'; let l: &'static str = "";
            // "a comment"
        }
        #[cfg(test)]
        mod tests { fn t() { let _ = "after the tests"; } }
    "#;
    let found = literals(sample);
    let loose: Vec<&str> =
        found.iter().filter(|l| l.loose() && has_letters(&l.text)).map(|l| l.text.as_str()).collect();
    assert_eq!(loose, ["Bare label"]);
    assert!(found.iter().any(|l| l.translated && l.text == "{n} items"), "a plural key is found inside trn");
}

fn loose_texts(sample: &str) -> Vec<String> {
    literals(sample).into_iter().filter(|l| l.loose() && has_letters(&l.text)).map(|l| l.text).collect()
}

#[test]
fn the_scan_sees_a_literal_passed_as_a_value_of_trf() {
    let sample = r#"fn f() { let s = trf("Hello {name}", &[("name", "Bob")]); let t = tr("Fine"); }"#;
    assert_eq!(loose_texts(sample), ["Bob"]);
}

#[test]
fn the_scan_takes_a_catalogue_entrys_english_as_a_key_and_its_code_and_data_names_as_not_text() {
    let sample = r#"const S: &[Sentence] = &[
        warning_sentence("uk.code", "Over by {over_by}.", &[("over_by", Money)]),
        warning_sentence_when("core_code", &[("reason", "values")], "Not applied.", &[("name", "Loose text")]),
        warning_sentence("Not a code", "Fine.", &[]),
        warning_sentence_when("code", &[("reason", "Loose value")], "Fine too.", &[]),
    ];"#;
    assert_eq!(loose_texts(sample), ["Loose text", "Not a code", "Loose value"]);
    let keys: Vec<String> = literals(sample).into_iter().filter(|l| l.translated).map(|l| l.text).collect();
    assert_eq!(keys, ["Over by {over_by}.", "Not applied.", "Fine.", "Fine too."]);
}

#[test]
fn the_scan_sees_text_inside_concat() {
    let sample = r#"fn f() { let s = concat!("Some ", "text"); let v = env!("CARGO_PKG_VERSION"); }"#;
    assert_eq!(loose_texts(sample), ["Some ", "text"]);
}

#[test]
fn the_scan_goes_on_after_a_test_item_that_is_not_a_module() {
    let sample = r#"
        #[cfg(test)]
        fn helper() {}
        fn f() { let _ = "after the helper"; }
        #[cfg(test)]
        mod tests { fn t() { let _ = "inside the tests"; } }
    "#;
    assert_eq!(loose_texts(sample), ["after the helper"]);
}

#[test]
fn the_names_that_are_not_text_are_all_used() {
    // A name that nothing uses any more is a hole a real label could hide in.
    let used: BTreeSet<String> = source_literals().into_iter().map(|(_, l)| l.text).collect();
    let unused: Vec<&&str> = NOT_TEXT.iter().filter(|name| !used.iter().any(|text| text.trim() == **name)).collect();
    assert!(unused.is_empty(), "listed in NOT_TEXT but not in the sources: {unused:?}");
}

/// The English keys of every `tr`, `trf` and `trn` call in the sources.
pub fn translated_keys() -> BTreeSet<String> {
    source_literals().into_iter().filter(|(_, l)| l.translated).map(|(_, l)| l.text).collect()
}
