//! Reading `PackData` against the schema the pack declares for it (docs/07 §5.6, R2). One reader
//! serves every place pack data appears, so a form built from a schema and the pack's parsing can't
//! disagree: an unknown field, a value of the wrong type or out of range, and a missing required
//! field are each an issue with the path of the value at fault. Nothing here panics on any input
//! (R9).

use std::collections::BTreeMap;

use retirecraft_core::{Date, FieldSet, FieldType, Issue, PackData, YearMonth};
use serde_json::Value;

/// An issue with the pack's code prefix.
pub fn issue(code: &str, path: &str, message: String) -> Issue {
    Issue { code: format!("us.{code}"), path: path.to_owned(), message, citation: None }
}

/// The path of `key` inside `path`.
pub fn child(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") }
}

/// One checked value.
#[derive(Clone, Debug, PartialEq)]
pub enum Read {
    /// A finite number inside the field's range: money, a rate or a whole number.
    Number(f64),
    /// Yes or no.
    Bool(bool),
    /// A choice's code.
    Choice(String),
    /// A month.
    Month(YearMonth),
    /// A date that is on the calendar.
    Date(Date),
    /// A group's own fields.
    Group(Fields),
    /// Free text.
    Text(String),
}

/// The fields given, each checked against its spec, by name. Fields left out are absent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields(pub BTreeMap<&'static str, Read>);

impl Fields {
    /// A number field, if given.
    pub fn number(&self, name: &str) -> Option<f64> {
        match self.0.get(name) {
            Some(Read::Number(n)) => Some(*n),
            _ => None,
        }
    }

    /// A yes-or-no field, if given.
    pub fn flag(&self, name: &str) -> Option<bool> {
        match self.0.get(name) {
            Some(Read::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    /// A choice field's code, if given.
    pub fn choice(&self, name: &str) -> Option<&str> {
        match self.0.get(name) {
            Some(Read::Choice(c)) => Some(c),
            _ => None,
        }
    }

    /// A month field, if given.
    pub fn month(&self, name: &str) -> Option<YearMonth> {
        match self.0.get(name) {
            Some(Read::Month(m)) => Some(*m),
            _ => None,
        }
    }
}

/// Reads `data`, found at `path` in the plan, against `fields`.
///
/// # Errors
/// Every problem found, each with its path.
pub fn read(fields: &FieldSet, data: &PackData, path: &str) -> Result<Fields, Vec<Issue>> {
    let mut issues = Vec::new();
    let read = read_object(fields, &data.0, path, &mut issues);
    match read {
        Some(found) if issues.is_empty() => Ok(found),
        _ => Err(issues),
    }
}

fn read_object(fields: &FieldSet, data: &Value, path: &str, issues: &mut Vec<Issue>) -> Option<Fields> {
    let Some(map) = data.as_object() else {
        issues.push(issue("not_an_object", path, "Expected a set of named fields".to_owned()));
        return None;
    };
    for key in map.keys() {
        if !fields.fields.iter().any(|f| f.name == key) {
            issues.push(issue("unknown_field", &child(path, key), format!("Unknown field `{key}`")));
        }
    }
    let mut found = Fields::default();
    for spec in &fields.fields {
        let at = child(path, spec.name);
        match map.get(spec.name) {
            None | Some(Value::Null) => {
                let optional_group = matches!(spec.ty, FieldType::Group { optional: true, .. });
                if spec.required && !optional_group {
                    issues.push(issue("missing_field", &at, format!("Missing field `{}`", spec.name)));
                }
            }
            Some(value) => {
                if let Some(v) = read_value(&spec.ty, spec.name, value, &at, issues) {
                    found.0.insert(spec.name, v);
                }
            }
        }
    }
    Some(found)
}

fn in_range<T: PartialOrd + Copy>(n: T, min: Option<T>, max: Option<T>) -> bool {
    min.is_none_or(|m| n >= m) && max.is_none_or(|m| n <= m)
}

fn range_message<T: std::fmt::Display>(name: &str, min: Option<T>, max: Option<T>) -> String {
    match (min, max) {
        (Some(lo), Some(hi)) => format!("`{name}` must be between {lo} and {hi}"),
        (Some(lo), None) => format!("`{name}` must be at least {lo}"),
        (None, Some(hi)) => format!("`{name}` must be at most {hi}"),
        (None, None) => format!("`{name}` is out of range"),
    }
}

fn read_value(ty: &FieldType, name: &str, value: &Value, at: &str, issues: &mut Vec<Issue>) -> Option<Read> {
    let wrong = |issues: &mut Vec<Issue>, what: &str| {
        issues.push(issue("wrong_type", at, format!("`{name}` must be {what}")));
        None
    };
    match ty {
        FieldType::Money { min, max } | FieldType::Rate { min, max } => {
            let Some(n) = value.as_f64().filter(|n| n.is_finite()) else { return wrong(issues, "a number") };
            if in_range(n, *min, *max) {
                Some(Read::Number(n))
            } else {
                issues.push(issue("out_of_range", at, range_message(name, *min, *max)));
                None
            }
        }
        FieldType::Integer { min, max } => {
            let Some(n) = value.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0) else {
                return wrong(issues, "a whole number");
            };
            // A whole number beyond `i64` is out of every range a field gives.
            let fits = n >= i64::MIN as f64 && n <= i64::MAX as f64;
            if fits && in_range(n as i64, *min, *max) {
                Some(Read::Number(n))
            } else {
                issues.push(issue("out_of_range", at, range_message(name, *min, *max)));
                None
            }
        }
        FieldType::Bool => match value.as_bool() {
            Some(b) => Some(Read::Bool(b)),
            None => wrong(issues, "true or false"),
        },
        FieldType::Choice(choices) => match value.as_str() {
            Some(code) if choices.iter().any(|c| c.code == code) => Some(Read::Choice(code.to_owned())),
            Some(code) => {
                let known: Vec<&str> = choices.iter().map(|c| c.code).collect();
                issues.push(issue(
                    "unknown_choice",
                    at,
                    format!("`{code}` is not one of the choices for `{name}`: {}", known.join(", ")),
                ));
                None
            }
            None => wrong(issues, "one of its choices"),
        },
        FieldType::YearMonth => match serde_json::from_value::<YearMonth>(value.clone()) {
            Ok(m) if (1..=12).contains(&m.month) => Some(Read::Month(m)),
            _ => wrong(issues, "a month: a year and a month from 1 to 12"),
        },
        FieldType::Date => match serde_json::from_value::<Date>(value.clone()) {
            Ok(d) if d.exists() => Some(Read::Date(d)),
            _ => wrong(issues, "a date on the calendar"),
        },
        FieldType::Group { fields, .. } => read_object(fields, value, at, issues).map(Read::Group),
        FieldType::Text => match value.as_str() {
            Some(s) => Some(Read::Text(s.to_owned())),
            None => wrong(issues, "text"),
        },
        // Whether the id names one of the household's people is the core's check (#434).
        FieldType::Person => match value.as_str() {
            Some(s) => Some(Read::Text(s.to_owned())),
            None => wrong(issues, "a person's id"),
        },
    }
}
