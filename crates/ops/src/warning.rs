//! The one shape of a warning in an ops result (docs/07 §9.2): `{code, message, path?, period?, tax_year?, person?,
//! account?, data?}`, with the fields that do not apply left out. The code is stable; the message is English.
//!
//! A run's warning gets its message from its English text (#110): the core's text for the code, or else the pack's
//! ([`Jurisdiction::warning_texts`]), the first whose `when` fits, with each argument filled from the warning's data.
//! A code with no text, or a warning whose data lacks an argument its text needs, gets a message that says it has no
//! description (rule 15): the code in words is never a message. `list_warning_texts` gives the same texts to the
//! interface, which writes them in the language in use.

use std::collections::BTreeMap;

use retirecraft_core::grid::Period;
use retirecraft_core::issue::Warning;
use retirecraft_core::model::plan::Plan;
use retirecraft_core::warning_text::{self, CORE_WARNING_TEXTS, WarningText};
use retirecraft_core::{Jurisdiction, Label, LabelArg};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::project::TaxYear;

/// How an argument of a warning text is written; the interface reads it from `list_warning_texts`.
pub use retirecraft_core::warning_text::TextArg;

/// A warning in an ops result.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OpWarning {
    /// A stable code.
    pub code: String,
    /// What it says, in English.
    pub message: String,
    /// Where in the household it points, if anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The period it arose in, by its index, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<usize>,
    /// The tax year of that period: given whenever `period` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax_year: Option<TaxYear>,
    /// The person it concerns, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    /// The account it concerns, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The values its text names, and what tells its texts apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
            tax_year: None,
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

/// The message of a warning whose code has no text, or whose data lacks an argument its text needs (rule 15).
pub fn no_description(code: &str) -> String {
    format!("There is no description of the warning `{code}` in this version")
}

/// What turns a run's warnings into [`OpWarning`]s: the pack whose texts and tax-year labels they use, the names of
/// the plan's items and the tax year of each period.
pub(crate) struct Words<'a> {
    pack: &'a dyn Jurisdiction,
    names: BTreeMap<String, String>,
    years: Vec<i32>,
}

impl<'a> Words<'a> {
    /// For warnings that name no item of a household and no period, such as the figures'.
    pub(crate) fn new(pack: &'a dyn Jurisdiction) -> Self {
        Words { pack, names: BTreeMap::new(), years: Vec::new() }
    }

    /// For the warnings of a run of `plan` over `periods`.
    pub(crate) fn of_run(pack: &'a dyn Jurisdiction, plan: &Plan, periods: &[Period]) -> Self {
        let people = plan.people.iter().map(|p| (&p.person.id, &p.person.name));
        let named = people
            .chain(plan.dependants.iter().map(|d| (&d.id, &d.name)))
            .chain(plan.accounts.iter().map(|a| (&a.account.id, &a.account.name)))
            .chain(plan.entitlements.iter().map(|e| (&e.entitlement.id, &e.entitlement.name)))
            .chain(plan.liabilities.iter().map(|l| (&l.id, &l.name)))
            .chain(plan.properties.iter().map(|p| (&p.id, &p.name)));
        let names = named.map(|(id, name)| (id.to_string(), name.clone())).collect();
        Words { pack, names, years: periods.iter().map(|p| p.tax_year).collect() }
    }

    /// Each of `warnings` in the shape of every ops result.
    pub(crate) fn all<'w>(&self, warnings: impl IntoIterator<Item = &'w Warning>) -> Vec<OpWarning> {
        warnings.into_iter().map(|w| self.warning(w)).collect()
    }

    /// One warning, its message rendered from its text, its period's tax year with it.
    pub(crate) fn warning(&self, w: &Warning) -> OpWarning {
        let year = w.period.and_then(|index| self.years.get(index).copied());
        OpWarning {
            code: w.code.to_owned(),
            message: self.message(w, year).unwrap_or_else(|| no_description(w.code)),
            path: None,
            period: w.period,
            tax_year: year.map(|y| TaxYear { tax_year: y, label: self.pack.tax_year_label(y) }),
            person: w.person.as_ref().map(ToString::to_string),
            account: w.account.as_ref().map(ToString::to_string),
            data: (!w.data.is_null()).then(|| w.data.clone()),
        }
    }

    /// The English of `w`, from the first text of its code that fits; `None` when there is none or an argument it
    /// needs is missing.
    fn message(&self, w: &Warning, year: Option<i32>) -> Option<String> {
        let text = texts(self.pack).find(|t| t.code == w.code && t.fits(&w.data))?;
        let mut label = Label::plain(text.english);
        for (name, kind) in text.args {
            label = label.with(name, self.argument(*kind, name, w, year)?);
        }
        Some(label.english())
    }

    /// One argument of a text, as `kind` says it is written; `None` when the warning lacks it.
    fn argument(&self, kind: TextArg, name: &str, w: &Warning, year: Option<i32>) -> Option<LabelArg> {
        if kind == TextArg::Account {
            let id = w.account.as_ref()?.to_string();
            return self.names.get(&id).cloned().map(LabelArg::Text);
        }
        let value = w.data.get(name)?;
        Some(match kind {
            TextArg::Money => LabelArg::Money(value.as_f64()?),
            TextArg::Exact => LabelArg::Number(value.as_f64()?),
            TextArg::Count => LabelArg::Number(value.as_u64()? as f64),
            TextArg::TaxYear => LabelArg::Text(self.pack.tax_year_label(i32::try_from(value.as_i64()?).ok()?)),
            TextArg::Month => LabelArg::Text(month(value)?),
            TextArg::Text => match value {
                Value::String(text) => LabelArg::Text(text.clone()),
                Value::Number(n) => LabelArg::Text(n.to_string()),
                _ => return None,
            },
            TextArg::Name => LabelArg::Text(self.names.get(value.as_str()?)?.clone()),
            TextArg::Target => {
                let id = value.as_str()?;
                // The tax year the warning arose in, or the plan's first: a target's label is the same in every year.
                let year = year.or_else(|| self.years.first().copied())?;
                let target = self.pack.targets(year).into_iter().find(|t| t.id.as_str() == id)?;
                LabelArg::Text(target.label_key.to_owned())
            }
            TextArg::Message => LabelArg::Text(value.as_str()?.to_owned()),
            TextArg::Account => return None,
        })
    }
}

/// A month given as `{year, month}` or as `YYYY-MM`, written `YYYY-MM`.
fn month(value: &Value) -> Option<String> {
    let (year, month) = match value {
        Value::String(text) => {
            let (year, month) = text.split_once('-')?;
            (year.parse::<i64>().ok()?, month.parse::<u64>().ok()?)
        }
        other => (other.get("year")?.as_i64()?, other.get("month")?.as_u64()?),
    };
    (1..=12).contains(&month).then(|| format!("{year:04}-{month:02}"))
}

/// The texts a warning of `pack`'s runs is found in: the core's, then the pack's.
pub(crate) fn texts(pack: &dyn Jurisdiction) -> impl Iterator<Item = &'static WarningText> {
    CORE_WARNING_TEXTS.iter().chain(pack.warning_texts())
}

/// A field a [`WarningTextOut`] asks for, and its value.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WhenOut {
    /// The data field.
    pub field: String,
    /// The value it must have (a boolean as `true` or `false`; a list must hold it).
    pub value: String,
}

/// An argument of a [`WarningTextOut`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ArgOut {
    /// Its name: the `{name}` in the English and the data field it is read from.
    pub name: String,
    /// How it is written.
    pub kind: TextArg,
}

/// A warning text as `list_warning_texts` gives it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WarningTextOut {
    /// The warning code it is for.
    pub code: String,
    /// Which of the code's warnings it is for; empty for all of them.
    pub when: Vec<WhenOut>,
    /// The English, which is the translation key, with a `{name}` for each argument.
    pub english: String,
    /// Each argument the English names.
    pub args: Vec<ArgOut>,
}

impl WarningTextOut {
    /// Whether a warning with `data` has the values `when` asks for, decided as the core decides it.
    pub fn fits(&self, data: &Value) -> bool {
        warning_text::fits(self.when.iter().map(|w| (w.field.as_str(), w.value.as_str())), data)
    }
}

impl From<&WarningText> for WarningTextOut {
    fn from(text: &WarningText) -> Self {
        let when =
            text.when.iter().map(|(field, value)| WhenOut { field: (*field).to_owned(), value: (*value).to_owned() });
        WarningTextOut {
            code: text.code.to_owned(),
            when: when.collect(),
            english: text.english.to_owned(),
            args: text.args.iter().map(|(name, kind)| ArgOut { name: (*name).to_owned(), kind: *kind }).collect(),
        }
    }
}

/// `list_warning_texts`' result.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WarningTextsOut {
    /// The pack.
    pub pack: String,
    /// The core's texts, then the pack's.
    pub texts: Vec<WarningTextOut>,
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

#[cfg(test)]
mod tests {
    use super::{Words, no_description};
    use retirecraft_core::Warning;
    use retirecraft_juris_uk::UkPack;
    use serde_json::{Value, json};

    fn warning(code: &'static str, data: Value) -> Warning {
        Warning { code, period: None, person: None, account: None, data }
    }

    #[test]
    fn a_warning_with_no_text_or_short_of_an_argument_says_it_has_no_description() {
        let uk = UkPack::new();
        let words = Words::new(&uk);
        let filled = words.warning(&warning("uk.no_relief_after_75", json!({ "unrelieved": 1500.0 })));
        assert_ne!(filled.message, no_description(filled.code.as_str()), "a code with a text is described");
        assert!(filled.message.contains("1500") && !filled.message.contains('{'), "{}", filled.message);
        let short = words.warning(&warning("uk.no_relief_after_75", Value::Null));
        assert_eq!(short.message, no_description("uk.no_relief_after_75"), "short of its argument");
        let unknown = words.warning(&warning("made_up.not_a_code", json!({ "amount": 1.0 })));
        assert_eq!(unknown.message, no_description("made_up.not_a_code"));
        assert!(unknown.message.contains("made_up.not_a_code") && !unknown.message.contains("made up"));
    }

    /// Words for the UK pack whose plan names a pension `pot` and a person `alex`, over one period of `year`.
    fn named(uk: &UkPack, year: i32) -> Words<'_> {
        let names = [("pot", "My pension"), ("alex", "Alex")].map(|(id, name)| (id.to_owned(), name.to_owned()));
        Words { pack: uk, names: names.into(), years: vec![year] }
    }

    #[test]
    fn a_month_is_read_from_either_form_and_one_out_of_range_is_missing() {
        let uk = UkPack::new();
        let words = named(&uk, 2030);
        let say = |month: Value| words.warning(&warning("uk.mpaa_triggered", json!({ "month": month }))).message;
        let text = say(json!("2030-04"));
        assert!(text.contains("2030-04"), "{text}");
        assert_eq!(say(json!({ "year": 2030, "month": 4 })), text, "the object form says the same");
        assert_eq!(say(json!("2030-13")), no_description("uk.mpaa_triggered"));
    }

    #[test]
    fn a_name_and_the_account_are_said_by_their_names_and_an_unknown_one_is_missing() {
        let uk = UkPack::new();
        let words = named(&uk, 2030);
        let property = |id: &str| warning("uk.property_basis_taken_as_nil", json!({ "property": id }));
        let named_one = words.warning(&property("alex")).message;
        assert!(named_one.contains("Alex") && !named_one.contains("alex"), "{named_one}");
        assert_eq!(words.warning(&property("nobody")).message, no_description("uk.property_basis_taken_as_nil"));
        let mut basis = warning("uk.gia_basis_taken_as_nil", Value::Null);
        assert_eq!(words.warning(&basis).message, no_description("uk.gia_basis_taken_as_nil"), "no account");
        basis.account = Some("pot".to_owned());
        assert!(words.warning(&basis).message.contains("My pension"));
    }

    #[test]
    fn a_target_is_said_by_its_label_in_the_warnings_tax_year() {
        let uk = UkPack::new();
        let year = 2026;
        let words = named(&uk, year);
        let Some(target) = retirecraft_core::Jurisdiction::targets(&uk, year).into_iter().next() else {
            panic!("the UK pack has targets in {year}");
        };
        let mut missed = warning("drawdown.target_missed", json!({ "target": target.id }));
        missed.period = Some(0);
        let text = words.warning(&missed).message;
        assert!(text.contains(target.label_key) && !text.contains(target.id.as_str()), "{text}");
        let unknown = warning("drawdown.target_missed", json!({ "target": "no.such_target" }));
        assert_eq!(words.warning(&unknown).message, no_description("drawdown.target_missed"));
    }
}
