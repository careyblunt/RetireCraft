//! Formatting every screen shares (docs/07 §11.7 C6): money through `retirecraft-money` in the region in use, a month,
//! a share of paths as a percentage, whether amounts are in today's money, and a pack's label with its arguments.

use crate::i18n::{region, tr, tr_text};
use crate::shell::results::Month;
use craft::i18n::{CalendarDate, DateFormat, DateLength, DateStyle, DateTime, Digits, Format, Region};
use retirecraft_money::{Currency, Money, Style};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    /// The date format for the region dates were last written for on this thread, kept so its formatter is built once.
    static DATES: RefCell<Option<(Region, DateFormat)>> = const { RefCell::new(None) };
}

/// Writes `amount` in the currency `code` for the region in use; the number and the code when the currency or the
/// region can't be written.
pub fn money(code: &str, amount: f64, style: Style) -> String {
    match Currency::from_code(code).ok().and_then(|c| Money::format(amount, c, &region(), style).ok()) {
        Some(text) => text,
        None => format!("{amount:.0} {code}"),
    }
}

/// The amount typed into a money field in the currency `code`, read as the region in use writes money, with or without
/// the symbol and grouping, and rounded once, at entry, to the currency's minor unit (P8). `None` when it is no amount.
pub fn money_typed(code: &str, text: &str) -> Option<f64> {
    Currency::from_code(code).ok().and_then(|c| Money::entry(text, c, &region()).ok())
}

/// A month as the region writes a month and year, such as `September 2035` (docs/07 §12.3, C6). ISO `YYYY-MM` when it
/// is no calendar month or the region can't write it.
pub fn month_text(month: Month) -> String {
    let Some(number) = u8::try_from(month.month).ok().filter(|m| (1..=12).contains(m)) else { return month.iso() };
    let text = with_dates(|dates| dates.year_month(i64::from(month.year), number));
    text.filter(|t| !t.is_empty()).unwrap_or_else(|| month.iso())
}

/// Runs `write` with the date format for the region in use, built once per region on this thread.
fn with_dates(write: impl FnOnce(&DateFormat) -> String) -> Option<String> {
    let region = region();
    DATES.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.as_ref().is_none_or(|(of, _)| *of != region) {
            let dates = DateFormat::new(&region).with_digits(Digits::Locale);
            *cell = Some((region, dates));
        }
        cell.as_ref().map(|(_, dates)| write(dates))
    })
}

/// A calendar date in the region's short form with the whole year, such as `21/09/1970` for en-GB, day first, and
/// `9/21/1970` for en-US, month first (docs/07 §12.1, C6). A region whose short form writes the year in two digits
/// (en-US's `9/21/70`) in ASCII digits is written with four, so a birth year is not read as another century; one
/// written in other digits is left as the region writes it. ISO `YYYY-MM-DD` when it
/// is no calendar date or the region can't write it.
pub fn date_text(year: i32, month: u32, day: u32) -> String {
    let iso = || format!("{year:04}-{month:02}-{day:02}");
    let date = u8::try_from(month)
        .ok()
        .zip(u8::try_from(day).ok())
        .and_then(|(month, day)| CalendarDate::new(i64::from(year), month, day));
    let Some(date) = date else { return iso() };
    let short = |date: CalendarDate| {
        let at = DateTime { date, hour: 0, minute: 0, second: 0 };
        let style = DateStyle { date: Some(DateLength::Short), time: None };
        with_dates(|dates| dates.format(at, style)).filter(|t| !t.is_empty())
    };
    let Some(text) = short(date) else { return iso() };
    // The run of digits that is the year is the one that changes with it; a year already in four digits is left alone.
    let next = CalendarDate { year: date.year + 1, month: date.month, day: date.day.min(28) };
    let probe = CalendarDate { day: date.day.min(28), ..date };
    let year_run = short(probe).zip(short(next)).and_then(|(a, b)| {
        let (a, b) = (digit_runs(&a), digit_runs(&b));
        (a.len() == b.len()).then(|| a.iter().zip(&b).position(|(x, y)| x.2 != y.2)).flatten()
    });
    let runs = digit_runs(&text);
    match year_run.and_then(|i| runs.get(i)) {
        Some((from, to, digits)) if digits.len() == 2 => {
            format!("{}{:04}{}", &text[..*from], year, &text[*to..])
        }
        _ => text,
    }
}

/// The runs of ASCII digits in `text`: where each starts and ends, and what it holds.
fn digit_runs(text: &str) -> Vec<(usize, usize, String)> {
    let mut runs: Vec<(usize, usize, String)> = Vec::new();
    for (at, c) in text.char_indices() {
        if !c.is_ascii_digit() {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.1 == at => {
                run.1 = at + 1;
                run.2.push(c);
            }
            _ => runs.push((at, at + 1, c.to_string())),
        }
    }
    runs
}

/// A share as a whole percentage, rounded down, so a share short of every path never reads as 100%; a share above none
/// that rounds down to 0 reads as "less than 1%", not as none.
pub fn percent(share: f64) -> String {
    let whole = (share * 100.0).floor().clamp(0.0, 100.0);
    if whole == 0.0 && share > 0.0 {
        tr("less than 1%").to_owned()
    } else {
        Format::new(&region(), Digits::Locale).percent(whole / 100.0, 0)
    }
}

/// A rate, such as inflation or a return, as a percentage with one decimal in the region's digits.
pub fn rate(value: f64) -> String {
    Format::new(&region(), Digits::Locale).percent(value, 1)
}

/// A fraction, such as a share of earnings, as a percentage in the region's digits and percent style, with at most
/// `digits` decimals and none it doesn't need: `0.05` is `5%`, `0.055` is `5.5%`, and `5,5 %` in a German region. The
/// value is rounded once, here, half away from zero, and written as rounded (P8).
pub fn rate_trimmed(value: f64, digits: u8) -> String {
    let scale = 10f64.powi(i32::from(digits));
    let units = (value * 100.0 * scale).round();
    let needed = (0..digits).find(|&d| (units / 10f64.powi(i32::from(digits - d))).fract() == 0.0).unwrap_or(digits);
    Format::new(&region(), Digits::Locale).percent(units / scale / 100.0, usize::from(needed))
}

/// A rate as a percentage at full precision, in the region's digits: as many decimals as it has, up to six, so a figure
/// of law such as 8.75% is never shown rounded.
pub fn rate_full(value: f64) -> String {
    rate_trimmed(value, 6)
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
/// in the region's short form ([`date_text`]).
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
        ArgOut::Date(date) => date_text(date.year, date.month, date.day),
        ArgOut::Money(amount) => money(currency, *amount, Style::NoMinor),
        ArgOut::Number(n) => decimal(*n, if n.fract() == 0.0 { 0 } else { 2 }),
        ArgOut::Text(text) => text.clone(),
    }
}
