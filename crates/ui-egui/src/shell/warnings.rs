//! The shell's one store of warnings (docs/07 §11.1, §11.7 C8): each run's warnings, keyed by the run, and the
//! validation Issues of a run the plan refused, grouped for the warnings panel: Issues first, then by tax year, person
//! and account.
//!
//! A warning is shown as its sentence from the catalogue ([`crate::sentences`]) with its code, and an Issue as its
//! message; one with no sentence is shown as its stable code and its data, never as a bare "Warning".

use crate::i18n::{tr, tr_text, trf};
use crate::sentences::{Context, Raised, sentence};
use retirecraft_ops::project::WarningOut;
use serde_json::Value;
use std::collections::BTreeMap;

/// One warning or Issue, as the panel shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellWarning {
    /// The stable code.
    pub code: String,
    /// A validation Issue (the plan was refused) rather than a run's warning.
    pub issue: bool,
    /// The tax year it arose in: the year and its label.
    pub tax_year: Option<(i32, String)>,
    /// The person it concerns.
    pub person: Option<String>,
    /// The account it concerns.
    pub account: Option<String>,
    /// Where in the household an Issue points.
    pub path: Option<String>,
    /// The amounts and names it carries.
    pub data: Value,
}

impl ShellWarning {
    /// A run's warning, from the `project` result.
    pub fn of_run(warning: &WarningOut) -> Self {
        ShellWarning {
            code: warning.code.clone(),
            issue: false,
            tax_year: warning.tax_year.as_ref().map(|year| (year.tax_year, year.label.clone())),
            person: warning.person.clone(),
            account: warning.account.clone(),
            path: None,
            data: warning.data.clone(),
        }
    }

    /// A validation Issue: its code, its path and its English message as its data.
    pub fn issue(code: &str, path: &str, message: &str) -> Self {
        ShellWarning {
            code: code.to_owned(),
            issue: true,
            tax_year: None,
            person: None,
            account: None,
            path: (!path.is_empty()).then(|| path.to_owned()),
            data: Value::String(message.to_owned()),
        }
    }

    /// The group the panel lists it under.
    pub fn group(&self) -> Group {
        if self.issue {
            Group::Issues
        } else if let Some((year, label)) = &self.tax_year {
            Group::TaxYear(*year, label.clone())
        } else if let Some(person) = &self.person {
            Group::Person(person.clone())
        } else if let Some(account) = &self.account {
            Group::Account(account.clone())
        } else {
            Group::General
        }
    }

    /// The warning in words, its names and amounts from `context`: its sentence, then what it concerns and its code;
    /// an Issue's message in place of the sentence. With no sentence, its code, then what it concerns and its data, so
    /// nothing is left out.
    pub fn text(&self, context: &Context) -> String {
        if let Some(said) = self.sentence(context) {
            let mut parts = self.concerns();
            parts.push(self.code.clone());
            return trf("{sentence} ({details})", &[("sentence", &said), ("details", &parts.join("; "))]);
        }
        let mut parts = self.concerns();
        parts.extend(data_text(&self.data));
        if parts.is_empty() {
            self.code.clone()
        } else {
            trf("{code}: {details}", &[("code", &self.code), ("details", &parts.join("; "))])
        }
    }

    /// The catalogue's sentence for a warning, or an Issue's message; `None` for neither.
    fn sentence(&self, context: &Context) -> Option<String> {
        if self.issue {
            return self.data.as_str().filter(|message| !message.is_empty()).map(tr_text);
        }
        sentence(&Raised { code: &self.code, data: &self.data, account: self.account.as_deref(), context })
    }

    /// What it concerns, in words: where it points, its tax year, its person and its account.
    fn concerns(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if let Some(path) = &self.path {
            parts.push(trf("at {path}", &[("path", path)]));
        }
        if let Some((_, label)) = &self.tax_year {
            parts.push(trf("tax year {year}", &[("year", label)]));
        }
        if let Some(person) = &self.person {
            parts.push(trf("person {id}", &[("id", person)]));
        }
        if let Some(account) = &self.account {
            parts.push(trf("account {id}", &[("id", account)]));
        }
        parts
    }
}

/// The data of a warning as `name: value` pieces, names in order; a string on its own is itself.
fn data_text(data: &Value) -> Vec<String> {
    match data {
        Value::Null => Vec::new(),
        // An empty message says nothing, so it is left out rather than shown as a bare "code: ".
        Value::String(text) if text.is_empty() => Vec::new(),
        Value::Object(map) => map
            .iter()
            .map(|(name, value)| trf("{name}: {value}", &[("name", name), ("value", &value_text(value))]))
            .collect(),
        other => vec![value_text(other)],
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// A heading of the warnings panel.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Validation Issues: listed first.
    Issues,
    /// The warnings of one tax year, in year order.
    TaxYear(i32, String),
    /// The warnings of one person that name no tax year.
    Person(String),
    /// The warnings of one account that name no tax year or person.
    Account(String),
    /// The rest.
    General,
}

impl Group {
    /// The heading in words.
    pub fn title(&self) -> String {
        match self {
            Group::Issues => tr("Issues").to_owned(),
            Group::TaxYear(_, label) => trf("Tax year {year}", &[("year", label)]),
            Group::Person(id) => trf("Person {id}", &[("id", id)]),
            Group::Account(id) => trf("Account {id}", &[("id", id)]),
            Group::General => tr("Other warnings").to_owned(),
        }
    }
}

/// The warnings of every run, keyed by run.
#[derive(Clone, Debug, Default)]
pub struct WarningStore {
    runs: BTreeMap<String, Vec<ShellWarning>>,
    /// The warnings of runs whose results went stale, kept out of the panel and the count until the run is made again:
    /// a warning the rerun says again is not new.
    set_aside: BTreeMap<String, Vec<ShellWarning>>,
}

impl WarningStore {
    /// Puts a run's warnings in place of that run's last ones, and says how many of them are new: not among the last.
    pub fn put(&mut self, run: &str, warnings: Vec<ShellWarning>) -> usize {
        let before = self.said(run);
        let new = warnings.iter().filter(|warning| !before.contains(warning)).count();
        self.set_aside.remove(run);
        self.runs.insert(run.to_owned(), warnings);
        new
    }

    /// The warnings `run` last said: those it holds, or those set aside when its result went stale. A rerun's warning
    /// among them is not new.
    pub fn said(&self, run: &str) -> &[ShellWarning] {
        self.runs.get(run).or_else(|| self.set_aside.get(run)).map(Vec::as_slice).unwrap_or_default()
    }

    /// Forgets every run's warnings: another household was opened.
    pub fn clear(&mut self) {
        self.runs.clear();
        self.set_aside.clear();
    }

    /// Forgets the warnings of every run whose key starts with `prefix`: the what-if runs, when the mode ends.
    pub fn forget(&mut self, prefix: &str) {
        self.runs.retain(|run, _| !run.starts_with(prefix));
        self.set_aside.retain(|run, _| !run.starts_with(prefix));
    }

    /// Forgets the warnings of `run` alone, so a warning its next run says is new again.
    pub fn remove(&mut self, run: &str) {
        self.runs.remove(run);
        self.set_aside.remove(run);
    }

    /// Takes the warnings of `run` out of the panel and the count, for its result is stale and has not been made
    /// again, but keeps what it said: when it is made again, only warnings it did not say before are new (C8).
    pub fn set_aside(&mut self, run: &str) {
        if let Some(warnings) = self.runs.remove(run) {
            self.set_aside.insert(run.to_owned(), warnings);
        }
    }

    /// How many warnings and Issues there are, in every run.
    pub fn count(&self) -> usize {
        self.runs.values().map(Vec::len).sum()
    }

    /// How many warnings and Issues `run` has; `None` when it has not run.
    pub fn count_of(&self, run: &str) -> Option<usize> {
        self.runs.get(run).map(Vec::len)
    }

    /// The warnings of `run`, as it put them; `None` when it has not run.
    pub fn of(&self, run: &str) -> Option<&[ShellWarning]> {
        self.runs.get(run).map(Vec::as_slice)
    }

    /// The warnings of `run` under their headings, in the panel's order; `None` when it has not run.
    pub fn groups_of(&self, run: &str) -> Option<Vec<(Group, Vec<&ShellWarning>)>> {
        self.runs.get(run).map(grouped)
    }

    /// The warnings under their headings, in the panel's order: Issues, then each tax year in order, each person, each
    /// account, and the rest.
    pub fn groups(&self) -> Vec<(Group, Vec<&ShellWarning>)> {
        grouped(self.runs.values().flatten())
    }
}

/// `warnings` under their headings, in the panel's order.
pub fn grouped<'a>(warnings: impl IntoIterator<Item = &'a ShellWarning>) -> Vec<(Group, Vec<&'a ShellWarning>)> {
    let mut groups: BTreeMap<Group, Vec<&ShellWarning>> = BTreeMap::new();
    for warning in warnings {
        groups.entry(warning.group()).or_default().push(warning);
    }
    groups.into_iter().collect()
}
