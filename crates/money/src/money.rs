use craft::i18n::{Digits, Format, Region};
use fixed_decimal::{Decimal, FloatPrecision, Sign};
use icu_experimental::dimension::currency::formatter::CurrencyFormatter;
use icu_experimental::dimension::currency::options::CurrencyFormatterOptions;
use icu_locale_core::Locale;

use crate::currency::Currency;
use crate::error::MoneyError;

/// How much of an amount is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// The currency's minor units: `$1,234.57`, `¥1,235`.
    Full,
    /// Rounded to whole units (projections): `$1,235`.
    NoMinor,
    /// Short, for chart axes: `$1.2M`, in the compact form CLDR gives the region, or the `Full` text
    /// when that is shorter.
    Compact,
}

/// Writing and reading money amounts. It holds no state: the functions are the API.
#[derive(Clone, Copy, Debug)]
pub struct Money;

impl Money {
    /// `amount` in `currency` as `region`'s number locale writes it: the symbol, its position and
    /// spacing, the grouping and decimal marks, and the sign all follow CLDR. The amount is
    /// rounded here, once: to the currency's minor unit for `Full`, to whole units for `NoMinor`,
    /// and to the compact form's own precision for `Compact`.
    ///
    /// # Errors
    ///
    /// `MoneyError::NotFinite` for NaN and infinities, `BadLocale` when `region.numbers` is not a
    /// language tag, and `NoData` when CLDR cannot write it.
    pub fn format(amount: f64, currency: Currency, region: &Region, style: Style) -> Result<String, MoneyError> {
        if !amount.is_finite() {
            return Err(MoneyError::NotFinite);
        }
        let locale = Locale::try_from_str(&region.numbers)
            .map_err(|_| MoneyError::BadLocale(region.numbers.chars().take(32).collect()))?;
        let icu_currency = currency.icu().ok_or(MoneyError::NoData)?;
        let options = CurrencyFormatterOptions::default();
        let mut value = Decimal::try_from_f64(amount, FloatPrecision::RoundTrip).map_err(|_| MoneyError::NotFinite)?;
        let digits = currency.minor_digits();
        let preferences = (&locale).into();
        let text = match style {
            Style::Full | Style::NoMinor => {
                let kept = if style == Style::Full { digits } else { 0 };
                round_once(&mut value, kept);
                let text = CurrencyFormatter::try_new_symbol(preferences, icu_currency, options)
                    .map(|f| f.format_fixed_decimal(&value).to_string())
                    .map_err(|_| MoneyError::NoData)?;
                if style == Style::NoMinor { without_minor(text, digits, region) } else { text }
            }
            Style::Compact => {
                round_once(&mut value, digits);
                let compact = CurrencyFormatter::try_new_compact_symbol(preferences, icu_currency, options)
                    .map(|f| f.format_fixed_decimal(&value).to_string())
                    .map_err(|_| MoneyError::NoData)?;
                // CLDR's compact forms can be longer than the plain number (`1,2 mil` against
                // `1.234` in pt-BR), and an axis label is never better for being longer.
                let full = CurrencyFormatter::try_new_symbol(preferences, icu_currency, options)
                    .map(|f| f.format_fixed_decimal(&value).to_string())
                    .map_err(|_| MoneyError::NoData)?;
                if compact.chars().count() <= full.chars().count() { compact } else { full }
            }
        };
        Ok(text)
    }

    /// The amount in `text`: what [`Money::format`] writes in `region`, and what people type or
    /// paste. The currency's symbol, narrow symbol or ISO code may stand before or after the
    /// number, with or without a space; a leading `-`, `−` or `+` and accounting parentheses
    /// (`(1,234.50)`) give the sign. Grouping, decimal marks and digits are read by
    /// [`Format::parse`]. `Compact` text (`$1.2M`) is not read.
    ///
    /// The result is not rounded.
    ///
    /// # Errors
    ///
    /// An error for anything else, never a zero: `MoneyError::Number` for text that is not a
    /// number, and `MoneyError::Currency` for a repeated currency mark.
    pub fn parse(text: &str, currency: Currency, region: &Region) -> Result<f64, MoneyError> {
        let (inner, negative) = accounting(text.trim());
        let stripped = strip_currency(inner, currency, region)?;
        let value = match Format::new(region, Digits::Latin).parse(&stripped) {
            Ok(v) => v,
            Err(_) => Format::from_tag(&region.numbers).parse(&stripped)?,
        };
        Ok(if negative { -value.abs() } else { value })
    }
}

/// `(1,234.50)` is minus 1,234.50.
fn accounting(text: &str) -> (&str, bool) {
    match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) => (inner, true),
        None => (text, false),
    }
}

/// The text without one mark of `currency`: the longest of its symbol, narrow symbol and code that
/// occurs. Any other letter or symbol is left for the number parser to refuse.
fn strip_currency(text: &str, currency: Currency, region: &Region) -> Result<String, MoneyError> {
    let mut marks = [currency.symbol(region), currency.narrow_symbol(region), currency.code().to_owned()];
    marks.sort_by_key(|m| std::cmp::Reverse(m.chars().count()));
    for mark in marks.iter().filter(|m| !m.is_empty()) {
        if let Some((before, after)) = text.split_once(mark.as_str()) {
            if after.contains(mark.as_str()) {
                return Err(MoneyError::Currency);
            }
            let gap = |c: char| c.is_whitespace();
            return Ok([before.trim_end_matches(gap), after.trim_start_matches(gap)].concat());
        }
    }
    Ok(text.to_owned())
}

/// Rounds `value` to `digits` minor digits, half away from zero, once; a value that rounds to
/// zero is written without a minus sign.
fn round_once(value: &mut Decimal, digits: u8) {
    value.round(-i16::from(digits));
    if value.absolute.is_zero() {
        value.sign = Sign::None;
    }
}

/// `text` for a value that is whole in the currency's minor unit, without the minor digits:
/// CLDR's currency pattern always writes them, so `$1,235.00` becomes `$1,235`. The decimal mark
/// and the `digits` digits after it are the only part removed.
fn without_minor(text: String, digits: u8, region: &Region) -> String {
    if digits == 0 {
        return text;
    }
    let (mark, _) = Format::from_tag(&region.numbers).separators();
    let wanted = usize::from(digits);
    let chars: Vec<char> = text.chars().collect();
    let found = chars.iter().enumerate().rev().find(|&(at, &c)| {
        let tail = chars.get(at + 1..).unwrap_or(&[]);
        c == mark && tail.iter().take_while(|d| d.is_numeric()).count() == wanted
    });
    match found {
        Some((at, _)) => chars.iter().enumerate().filter(|&(i, _)| i < at || i > at + wanted).map(|(_, c)| c).collect(),
        None => text,
    }
}
