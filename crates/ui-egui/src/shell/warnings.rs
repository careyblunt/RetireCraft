//! The shell's one store of warnings (docs/07 §11.1, §11.7 C8): each run's warnings, keyed by the run, and the
//! validation Issues of a run the plan refused, grouped for the warnings panel: Issues first, then by tax year, person
//! and account.
//!
//! A warning is shown as its sentence from the catalogue ([`crate::sentences`]), and an Issue as its message, with what
//! it concerns and its code in a details line; one with neither says so, with its code and its data in the details.

use crate::i18n::{tr, trf};
use crate::sentences::{Context, Raised, Said, said};
use retirecraft_ops::warning::OpWarning;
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
    /// Its English message as ops gave it, said when it has no sentence here (#110): a run's warning with no text in
    /// the context in use is said in ops's English rather than as having no description.
    pub message: Option<String>,
}

impl ShellWarning {
    /// A run's warning, from the `project` result, with its English message, which is said when it has no sentence.
    pub fn of_run(warning: &OpWarning) -> Self {
        ShellWarning {
            code: warning.code.clone(),
            issue: false,
            tax_year: warning.tax_year.as_ref().map(|year| (year.tax_year, year.label.clone())),
            person: warning.person.clone(),
            account: warning.account.clone(),
            path: None,
            data: warning.data.clone().unwrap_or(Value::Null),
            message: Some(warning.message.clone()),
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
            message: None,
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

    /// The warning in words, its names and amounts from `context` ([`said`]): its sentence, or an Issue's message;
    /// then what it concerns and its code in the details.
    pub fn said(&self, context: &Context) -> Said {
        // An Issue's data is its message; a run's or a screen's warning carries its own.
        let message = self.message.as_deref().or(self.data.as_str());
        let data = if self.data.is_string() { &Value::Null } else { &self.data };
        let raised = Raised { code: &self.code, data, account: self.account.as_deref(), context };
        said(&raised, message, self.concerns())
    }

    /// The warning on one line: its sentence, then what it concerns and its code.
    pub fn text(&self, context: &Context) -> String {
        self.said(context).line()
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
