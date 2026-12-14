//! Checking the pack's `PackData` against the schemas it declares (docs/07 §5.6, R2). One reader
//! serves every place pack data appears: it walks the [`FieldSet`], rejects unknown fields, wrong
//! types and values out of range, and reports each problem with the path of the value at fault.
//! It never ignores a field and never panics on any input (R9).

use retirecraft_core::{CmpOp, Condition, FieldSet, FieldType, FieldValue, Issue, PackData, time::days_in_month};
use serde_json::{Map, Value};

/// An issue with the pack's prefix.
pub fn issue(code: &str, path: &str, message: String) -> Issue {
    Issue { code: format!("uk.{code}"), path: path.to_owned(), message, citation: None }
}

/// `key` under `path`.
pub fn child(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") }
}

/// Every problem with `data` against `fields`, found at `path` in the plan. An empty list means
/// the data is valid.
pub fn check(data: &PackData, fields: &FieldSet, path: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_value(&data.0, fields, path, &mut issues);
    issues
}

fn check_value(data: &Value, fields: &FieldSet, path: &str, issues: &mut Vec<Issue>) {
    let Some(map) = data.as_object() else {
        issues.push(issue("not_an_object", path, "Expected a set of named fields".to_owned()));
        return;
    };
    for key in map.keys() {
        if !fields.fields.iter().any(|f| f.name == key.as_str()) {
            issues.push(issue("unknown_field", &child(path, key), format!("Unknown field `{key}`")));
        }
    }
    for field in &fields.fields {
        let at = child(path, field.name);
        let shown = field.shown_when.as_ref().is_none_or(|c| holds(c, map));
        match map.get(field.name) {
            None if field.required && shown => {
                issues.push(issue("missing_field", &at, format!("Missing field `{}`", field.name)));
            }
            None => {}
            Some(_) if !shown => issues.push(issue(
                "field_not_applicable",
                &at,
                format!("`{}` does not apply with the other values given", field.name),
            )),
            Some(value) => check_type(value, &field.ty, field.name, &at, issues),
        }
    }
}

/// Whether a `shown_when` condition holds. A condition on a field that is absent does not hold.
fn holds(condition: &Condition, map: &Map<String, Value>) -> bool {
    let Some(value) = map.get(condition.field) else { return false };
    let ordering = match (&condition.value, value) {
        (FieldValue::Number(want), Value::Number(n)) => n.as_f64().and_then(|n| n.partial_cmp(want)),
        (FieldValue::Bool(want), Value::Bool(b)) => Some(b.cmp(want)),
        (FieldValue::Choice(want), Value::String(s)) => Some(s.as_str().cmp(want)),
        _ => None,
    };
    let Some(ordering) = ordering else { return false };
    match condition.op {
        CmpOp::Eq => ordering.is_eq(),
        CmpOp::Ne => ordering.is_ne(),
        CmpOp::Lt => ordering.is_lt(),
        CmpOp::Le => ordering.is_le(),
        CmpOp::Gt => ordering.is_gt(),
        CmpOp::Ge => ordering.is_ge(),
    }
}

fn in_range(n: f64, min: Option<f64>, max: Option<f64>) -> bool {
    min.is_none_or(|m| n >= m) && max.is_none_or(|m| n <= m)
}

fn range_text(min: Option<f64>, max: Option<f64>) -> String {
    match (min, max) {
        (Some(lo), Some(hi)) => format!("between {lo} and {hi}"),
        (Some(lo), None) => format!("at least {lo}"),
        (None, Some(hi)) => format!("at most {hi}"),
        (None, None) => "a number".to_owned(),
    }
}

/// A whole number in `[min, max]` from a JSON number, or `None`.
fn whole(value: &Value, min: i64, max: i64) -> Option<i64> {
    let n = value.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0)?;
    (n >= min as f64 && n <= max as f64).then_some(n as i64)
}

fn check_type(value: &Value, ty: &FieldType, name: &str, at: &str, issues: &mut Vec<Issue>) {
    match ty {
        FieldType::Money { min, max } | FieldType::Rate { min, max } => {
            match value.as_f64().filter(|n| n.is_finite()) {
                None => issues.push(issue("wrong_type", at, format!("`{name}` must be a number"))),
                Some(n) if !in_range(n, *min, *max) => {
                    issues.push(issue("out_of_range", at, format!("`{name}` must be {}", range_text(*min, *max))))
                }
                Some(_) => {}
            }
        }
        FieldType::Integer { min, max } => {
            let lo = min.unwrap_or(i64::MIN);
            let hi = max.unwrap_or(i64::MAX);
            if value.as_f64().is_none_or(|n| !n.is_finite() || n.fract() != 0.0) {
                issues.push(issue("wrong_type", at, format!("`{name}` must be a whole number")));
            } else if whole(value, lo, hi).is_none() {
                let range = range_text(min.map(|m| m as f64), max.map(|m| m as f64));
                issues.push(issue("out_of_range", at, format!("`{name}` must be {range}")));
            }
        }
        FieldType::Bool => {
            if !value.is_boolean() {
                issues.push(issue("wrong_type", at, format!("`{name}` must be true or false")));
            }
        }
        FieldType::Choice(choices) => match value.as_str() {
            Some(code) if choices.iter().any(|c| c.code == code) => {}
            _ => {
                let codes: Vec<&str> = choices.iter().map(|c| c.code).collect();
                issues.push(issue("wrong_choice", at, format!("`{name}` must be one of: {}", codes.join(", "))));
            }
        },
        FieldType::YearMonth => {
            if !is_year_month(value) {
                issues.push(issue("wrong_type", at, format!("`{name}` must be a month: {{ year, month }}")));
            }
        }
        FieldType::Date => {
            if !is_date(value) {
                issues.push(issue("wrong_type", at, format!("`{name}` must be a date: {{ year, month, day }}")));
            }
        }
        FieldType::Group { fields, .. } => check_value(value, fields, at, issues),
        FieldType::Text => {
            if !value.is_string() {
                issues.push(issue("wrong_type", at, format!("`{name}` must be text")));
            }
        }
        // Whether the id names one of the household's people is the core's check (#434).
        FieldType::Person => {
            if !value.is_string() {
                issues.push(issue("wrong_type", at, format!("`{name}` must be a person's id")));
            }
        }
    }
}

/// The keys of `value`, if it is an object with exactly those keys.
fn exactly<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Map<String, Value>> {
    value.as_object().filter(|m| m.len() == keys.len() && keys.iter().all(|k| m.contains_key(*k)))
}

fn is_year_month(value: &Value) -> bool {
    exactly(value, &["year", "month"]).is_some_and(|m| {
        let year = m.get("year").and_then(|y| whole(y, i64::from(i32::MIN), i64::from(i32::MAX)));
        let month = m.get("month").and_then(|v| whole(v, 1, 12));
        year.is_some() && month.is_some()
    })
}

fn is_date(value: &Value) -> bool {
    exactly(value, &["year", "month", "day"]).is_some_and(|m| {
        let year = m.get("year").and_then(|y| whole(y, i64::from(i32::MIN), i64::from(i32::MAX)));
        let month = m.get("month").and_then(|v| whole(v, 1, 12));
        let day = m.get("day").and_then(|v| whole(v, 1, 31));
        match (year, month, day) {
            (Some(y), Some(mo), Some(d)) => {
                let (Ok(y), Ok(mo)) = (i32::try_from(y), u8::try_from(mo)) else { return false };
                days_in_month(y, mo).is_some_and(|last| d <= i64::from(last))
            }
            _ => false,
        }
    })
}
