//! The one shape of a warning in an ops result (docs/07 §9.2): `{code, message, path?, period?, person?, account?,
//! data?}`, with the fields that do not apply left out. The code is stable; the message is English for a reader without
//! the catalogue.

use retirecraft_core::issue::Warning;
use serde::Serialize;
use serde_json::Value;

/// A warning in an ops result.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct OpWarning {
    /// A stable code.
    pub code: String,
    /// What it says, in English.
    pub message: String,
    /// Where in the household it points, if anywhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The period it arose in, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<usize>,
    /// The person it concerns, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    /// The account it concerns, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Amounts and names its message needs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl OpWarning {
    /// A warning with a code and a message.
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        OpWarning {
            code: code.to_owned(),
            message: message.into(),
            path: None,
            period: None,
            person: None,
            account: None,
            data: None,
        }
    }

    /// With the path it points at.
    #[must_use]
    pub fn at(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// With the data its message needs.
    #[must_use]
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

impl From<&Warning> for OpWarning {
    /// A run's warning: its message is its code in words, since the interface translates the code.
    fn from(w: &Warning) -> Self {
        OpWarning {
            code: w.code.to_owned(),
            message: w.code.replace('_', " "),
            path: None,
            period: w.period,
            person: w.person.clone(),
            account: w.account.clone(),
            data: (!w.data.is_null()).then(|| w.data.clone()),
        }
    }
}

/// `result` with `warnings` added to it as the `warnings` field; unchanged when there are none.
pub(crate) fn with_warnings(mut result: Value, warnings: Vec<OpWarning>) -> Value {
    if warnings.is_empty() {
        return result;
    }
    if let Some(map) = result.as_object_mut() {
        let list: Vec<Value> = warnings.iter().filter_map(|w| serde_json::to_value(w).ok()).collect();
        match map.get_mut("warnings").and_then(Value::as_array_mut) {
            Some(existing) => existing.extend(list),
            None => {
                map.insert("warnings".to_owned(), Value::Array(list));
            }
        }
    }
    result
}
