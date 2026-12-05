//! Formatting every screen shares (docs/07 §11.7 C6): money through `retirecraft-money` in the region in use, a month,
//! a share of paths as a percentage, whether amounts are in today's money, and a pack's label with its arguments.

use crate::i18n::{region, tr, tr_text, trf};
use crate::shell::results::Month;
use craft::i18n::{Digits, Format};
use retirecraft_money::{Currency, Money, Style};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Writes `amount` in the currency `code` for the region in use; the number and the code when the currency or the
/// region can't be written.
pub fn money(code: &str, amount: f64, style: Style) -> String {
    match Currency::from_code(code).ok().and_then(|c| Money::format(amount, c, &region(), style).ok()) {
        Some(text) => text,
        None => format!("{amount:.0} {code}"),
    }
}

/// A month as `YYYY-MM`, the ISO fallback of C6 until dates are formatted for the locale.
pub fn month_text(month: Month) -> String {
    month.iso()
}

/// A share as a whole percentage, rounded down, so a share short of every path never reads as 100%; a share above none
/// that rounds down to 0 reads as "less than 1%", not as none.
pub fn percent(share: f64) -> String {
    let whole = (share * 100.0).floor().clamp(0.0, 100.0) as u32;
    if whole == 0 && share > 0.0 { tr("less than 1%").to_owned() } else { trf("{n}%", &[("n", &whole.to_string())]) }
}

/// A rate, such as inflation or a return, as a percentage with one decimal in the region's digits.
pub fn rate(value: f64) -> String {
    Format::new(&region(), Digits::Locale).percent(value, 1)
}

/// A rate as a percentage at full precision, in the region's digits: as many decimals as it has, up to six, so a figure
/// of law such as 8.75% is never shown rounded.
pub fn rate_full(value: f64) -> String {
    let percent = value * 100.0;
    let digits = (0..=6)
        .find(|d| {
            let scale = 10f64.powi(*d);
            ((percent * scale).round() / scale - percent).abs() < 1e-9
        })
        .unwrap_or(6);
    Format::new(&region(), Digits::Locale).percent(value, digits as usize)
}

/// A whole number in the region's digits.
pub fn integer(n: u64) -> String {
    Format::new(&region(), Digits::Locale).integer(n)
}

/// A number with `digits` decimals in the region's digits.
pub fn decimal(value: f64, digits: usize) -> String {
    Format::new(&region(), Digits::Locale).number(value, digits)
}

/// What the amounts are in: today's money (real) or the money of each year (nominal).
pub fn basis(real: bool) -> &'static str {
    if real { tr("in today's money") } else { tr("in the money of each year") }
}

/// A date as a label's argument gives it.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct DateOut {
    /// The year.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u32,
    /// The day of the month.
    pub day: u32,
}

/// One argument of a label (#102), which the app writes itself (C6).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub enum ArgOut {
    /// A calendar date.
    Date(DateOut),
    /// An amount of money, in the plan's currency.
    Money(f64),
    /// A plain number, such as an age.
    Number(f64),
    /// Text, shown as it is.
    Text(String),
}

/// A label as the operations give it (#102): the English catalogue key with placeholders, its arguments, and the
/// English text.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct LabelOut {
    /// The catalogue key, with a `{name}` for each argument.
    pub key: String,
    /// The arguments by name.
    #[serde(default)]
    pub args: BTreeMap<String, ArgOut>,
    /// The English text, the fallback.
    pub text: String,
}

/// A label in the language in use: its key translated, with each argument written by the app (C6). A date is written
/// as ISO `YYYY-MM-DD` until dates are formatted for the locale.
pub fn label_text(label: &LabelOut, currency: &str) -> String {
    if label.key.is_empty() {
        return tr_text(&label.text);
    }
    let args: Vec<(String, String)> =
        label.args.iter().map(|(name, value)| (name.clone(), arg_text(value, currency))).collect();
    let pairs: Vec<(&str, &str)> = args.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
    craft::i18n::fmt(&tr_text(&label.key), &pairs)
}

fn arg_text(value: &ArgOut, currency: &str) -> String {
    match value {
        ArgOut::Date(date) => format!("{:04}-{:02}-{:02}", date.year, date.month, date.day),
        ArgOut::Money(amount) => money(currency, *amount, Style::NoMinor),
        ArgOut::Number(n) => decimal(*n, if n.fract() == 0.0 { 0 } else { 2 }),
        ArgOut::Text(text) => text.clone(),
    }
}
