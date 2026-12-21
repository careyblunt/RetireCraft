//! Warnings in words (docs/07 §11.7 C8, gap 34): each warning code's sentence, a translation key with named arguments
//! filled from the warning's `data`. A code with no sentence, or a warning whose data lacks an argument its sentence
//! needs, is said in its English message where it has one, or else in a sentence that says it has none; its code and
//! its data then go in its details.
//!
//! Every place that shows a warning says it through [`said`] and shows it with [`show`] or [`notice`] (#306): the
//! sentence is the main text, and what it concerns (never its code, which is data for automation, not words for a person) is a details line under it, never the text.
//!
//! The sentences are not the interface's (#110): the core and each pack own the English texts of their codes, and
//! the interface reads them through ops, with `list_warning_texts` ([`read_texts`]), into a [`Context`]. So a new
//! country needs no change here (§12.7). Issues need no text: each carries its English message, which is its
//! translation key.
//!
//! The English of each text is a translation key (rule 16), written here in the language in use. Names, tax years and
//! targets come from the [`Context`] too: a sentence never shows an id in their place, and one whose name is not known
//! is not used.

use crate::format::{decimal, integer, money, month_text};
use crate::i18n::{tr, tr_text, trf};
use crate::screens::data::{HouseholdData, TargetData};
use crate::shell::results::{Month, read};
use craft::egui::Ui;
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Show as _, ShowContainer as _};
use craft::ui::display::Shade;
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use retirecraft_money::Style;
use retirecraft_ops::Session;
use retirecraft_ops::pack_lists::LIST_WARNING_TEXTS;
use retirecraft_ops::project::Output;
use retirecraft_ops::warning::{TextArg, WarningTextOut, WarningTextsOut};
use serde_json::Value;
use std::collections::BTreeMap;

/// What the sentences need, all read through ops: the texts of the core's and the pack's warnings, and besides a
/// warning's own data the currency of the household's amounts, the pack's label of each tax year, the names of the
/// household's items and the labels of the pack's targets. What it lacks, a sentence that needs it is not used for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    /// The texts of the warnings of the core and the household's pack, from `list_warning_texts`.
    pub texts: Vec<WarningTextOut>,
    /// The currency of the household's amounts.
    pub currency: Option<String>,
    /// The pack's label of each tax year, by the year it starts in.
    pub tax_years: BTreeMap<i32, String>,
    /// The name of each person, account, property, debt and other item, by its id.
    pub names: BTreeMap<String, String>,
    /// The English label (the catalogue key) of each of the pack's targets, by its id.
    pub targets: BTreeMap<String, String>,
}

impl Context {
    /// What a projection's result gives: the currency, the labels of its tax years and the people's names.
    pub fn of_output(output: &Output) -> Self {
        let periods = output.periods.iter().map(|p| (p.tax_year, p.label.clone()));
        let figures = output.figures.years.iter().map(|y| (y.tax_year, y.label.clone()));
        Context {
            texts: Vec::new(),
            currency: Some(output.currency.clone()),
            tax_years: periods.chain(figures).collect(),
            names: output.people.iter().map(|p| (p.id.clone(), p.name.clone())).collect(),
            targets: BTreeMap::new(),
        }
    }

    /// What a household gives: its currency and the names of its items.
    pub fn of_household(household: &HouseholdData) -> Self {
        let mut context = Context { currency: Some(household.currency.clone()), ..Context::default() };
        context.add_names(household);
        context
    }

    /// Adds the names of the household's items.
    pub fn add_names(&mut self, household: &HouseholdData) {
        let h = household;
        let named = h.people.iter().map(|p| (&p.id, &p.name)).chain(h.dependants.iter().map(|d| (&d.id, &d.name)));
        let named = named
            .chain(h.accounts.iter().map(|a| (&a.id, &a.name)))
            .chain(h.entitlements.iter().map(|e| (&e.id, &e.name)))
            .chain(h.liabilities.iter().map(|d| (&d.id, &d.name)))
            .chain(h.properties.iter().map(|p| (&p.id, &p.name)));
        self.names.extend(named.map(|(id, name)| (id.clone(), name.clone())));
    }

    /// Sets the texts of the warnings, as [`read_texts`] gives them.
    pub fn add_texts(&mut self, texts: Vec<WarningTextOut>) {
        self.texts = texts;
    }

    /// Adds the labels of the pack's targets.
    pub fn add_targets(&mut self, targets: &[TargetData]) {
        self.targets.extend(targets.iter().map(|t| (t.id.clone(), t.label_key.clone())));
    }
}

/// The texts of the warnings of the core and `pack`, through ops; none when they cannot be read, and a warning is
/// then said in its English message.
pub fn read_texts(session: &Session, pack: &str) -> Vec<WarningTextOut> {
    retirecraft_ops::call(session, LIST_WARNING_TEXTS, serde_json::json!({ "pack": pack }))
        .and_then(read::<WarningTextsOut>)
        .map(|listed| listed.texts)
        .unwrap_or_default()
}

/// A warning as its sentence reads it.
#[derive(Clone, Copy, Debug)]
pub struct Raised<'a> {
    /// Its code.
    pub code: &'a str,
    /// Its data.
    pub data: &'a Value,
    /// The id of the account it concerns, if any.
    pub account: Option<&'a str>,
    /// The names and labels its sentence may need.
    pub context: &'a Context,
}

/// The text of the warning: the first of its code whose `when` fits its data.
fn text_of<'a>(raised: &Raised<'a>) -> Option<&'a WarningTextOut> {
    raised.context.texts.iter().find(|t| t.code == raised.code && t.fits(raised.data))
}

/// The warning's sentence in the language in use, or `None` when there is no text for it or an argument the sentence
/// needs is missing: the caller then shows the code and the data, as before.
pub fn sentence(raised: &Raised) -> Option<String> {
    let entry = text_of(raised)?;
    let mut filled = Vec::with_capacity(entry.args.len());
    for arg in &entry.args {
        filled.push((arg.name.as_str(), written(arg.kind, &arg.name, raised)?));
    }
    let pairs: Vec<(&str, &str)> = filled.iter().map(|(name, value)| (*name, value.as_str())).collect();
    Some(craft::i18n::fmt(tr_text(&entry.english).as_str(), &pairs))
}

/// A warning in words, as every screen shows it (C8): the sentence is the main text; the details say what it concerns
/// and, with no sentence for it, its data. Its code is never shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// The warning's sentence, its own English message, or a sentence saying it has none.
    pub sentence: String,
    /// What it concerns, its data where the sentence does not say it, and its code: a line under the sentence.
    pub details: String,
}

impl Said {
    /// The sentence and its details on one line, for a place with room for one: "{sentence} ({details})".
    pub fn line(&self) -> String {
        if self.details.is_empty() {
            return self.sentence.clone();
        }
        trf("{sentence} ({details})", &[("sentence", &self.sentence), ("details", &self.details)])
    }
}

/// The warning in words: its sentence from its text, or else `message`, its English message (a translation key), or
/// else a sentence that says why there is neither, with its data in the details. `concerns` are what it concerns, in
/// words, which go in the details before the code.
///
/// A message that is only the code, or the code in words, is no message: it is never shown as if it were a sentence
/// (AGENTS.md rule 15). Ops never gives one (#110), and a warning built elsewhere is held to the same.
pub fn said(raised: &Raised, message: Option<&str>, concerns: Vec<String>) -> Said {
    let mut details = concerns;
    let in_words = raised.code.replace('_', " ");
    let message = message.map(str::trim).filter(|m| !m.is_empty() && *m != in_words && *m != raised.code);
    let found = sentence(raised).or_else(|| message.map(tr_text));
    let sentence = found.unwrap_or_else(|| {
        details.extend(data_text(raised.data));
        if text_of(raised).is_some() {
            // It has a text, but a name, tax year or amount it needs could not be read here.
            tr("This warning's description needs details that could not be read here.").to_owned()
        } else {
            tr("There is no description of this warning in this version.").to_owned()
        }
    });
    Said { sentence, details: details.join("; ") }
}

/// The data of a warning as `name: value` pieces, names in order; a string on its own is itself.
fn data_text(data: &Value) -> Vec<String> {
    match data {
        Value::Null => Vec::new(),
        // An empty message says nothing, so it is left out rather than shown as an empty piece.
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

/// Shows a warning as plain text: its sentence, and its details in a muted line under it.
pub fn show(ui: &mut Ui, said: &Said) {
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        craft::ui::display::Text::new(said.sentence.clone()).show(ui);
        if !said.details.is_empty() {
            craft::ui::display::Text::new(said.details.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
        }
    });
}

/// A warning as a notice: its sentence as the message, and its details in a muted line under it.
pub fn notice(said: &Said) -> Notice<'static> {
    // A notice's message is a caption, so its details line is one too, and no larger than what it belongs to.
    let notice = Notice::new(Tone::Warn, said.sentence.clone());
    if said.details.is_empty() {
        return notice;
    }
    let details = craft::ui::display::Text::new(said.details.clone()).role(TypeRole::Caption).shade(Shade::Muted);
    notice.content(details, |_| ())
}

/// A month given as `{year, month}` or as `YYYY-MM`.
fn month_of(value: &Value) -> Option<Month> {
    match value {
        Value::String(text) => {
            let (year, month) = text.split_once('-')?;
            let month = Month { year: year.parse().ok()?, month: month.parse().ok()? };
            (1..=12).contains(&month.month).then_some(month)
        }
        other => serde_json::from_value(other.clone()).ok(),
    }
}

/// A number in full, with as many decimals as it has.
fn exact(n: f64) -> String {
    let digits = n.to_string().split_once('.').map_or(0, |(_, decimals)| decimals.len());
    decimal(n, digits)
}

/// One argument written as `arg` says, or `None` when the warning lacks it.
fn written(arg: TextArg, name: &str, raised: &Raised) -> Option<String> {
    let context = raised.context;
    if arg == TextArg::Account {
        return raised.account.and_then(|id| context.names.get(id)).cloned();
    }
    let value = raised.data.get(name)?;
    match arg {
        TextArg::Money => {
            let amount = value.as_f64()?;
            Some(match &context.currency {
                Some(code) => money(code, amount, Style::NoMinor),
                None => decimal(amount, 0),
            })
        }
        TextArg::Exact => value.as_f64().map(exact),
        TextArg::Count => Some(integer(value.as_u64()?)),
        TextArg::TaxYear => context.tax_years.get(&i32::try_from(value.as_i64()?).ok()?).cloned(),
        TextArg::Month => month_of(value).map(month_text),
        TextArg::Text => match value {
            Value::String(text) => Some(text.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
        TextArg::Name => context.names.get(value.as_str()?).cloned(),
        TextArg::Target => context.targets.get(value.as_str()?).map(|key| tr_text(key)),
        TextArg::Message => value.as_str().map(tr_text),
        TextArg::Account => None,
    }
}
