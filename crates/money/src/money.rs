use craft::i18n::{Digits, Format, Region};
use fixed_decimal::{Decimal, FloatPrecision, Sign, SignedRoundingMode, UnsignedRoundingMode};
use icu_experimental::dimension::currency::CurrencyType;
use icu_experimental::dimension::currency::formatter::{CurrencyFormatter, CurrencyFormatterPreferences};
use icu_experimental::dimension::currency::options::CurrencyFormatterOptions;
use icu_locale_core::Locale;

use crate::currency::Currency;
use crate::error::MoneyError;

/// How much of an amount is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// The currency's minor units: `$1,234.57`, `Â¥1,235`.
    Full,
    /// Rounded to whole units (projections): `$1,235`.
    NoMinor,
    /// Short, for chart axes: `$1.2M`, in the compact form CLDR gives the region, or the `Full` text
    /// when that is shorter.
    Compact,
    /// As a field shows an amount to edit: the currency's minor units when the amount has any, else whole units
    /// (`£10,000`, `£10,000.50`), so what is typed back reads as the amount it shows.
    Entry,
}

/// Writing and reading money amounts. It holds no state: the functions are the API.
#[derive(Clone, Copy, Debug)]
pub struct Money;

impl Money {
    /// `amount` in `currency` as `region` writes it.
    ///
    /// CLDR decides the currency symbol, where it stands, the spacing around it, and the minus
    /// sign and its place. The number between them is written by [`Format`] for the same region,
    /// so money and plain numbers never disagree: the same decimal and grouping marks, the system's
    /// overrides included, and the same digits (docs/07 Â§12.3).
    ///
    /// The amount is rounded here, once (P8), half away from zero on its shortest decimal form
    /// (`1.005` is `1.01`, `-2.5` is `-3`): to the currency's minor unit for `Full`, to whole units
    /// for `NoMinor`, and for `Compact` to the precision CLDR shows after scaling (`$1.3M` for
    /// 1,250,000). An amount that rounds to zero is written without a minus sign.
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
        let value = Decimal::try_from_f64(amount, FloatPrecision::RoundTrip).map_err(|_| MoneyError::NotFinite)?;
        let writer = Writer { locale, currency, region, format: Format::new(region, Digits::Locale) };
        let digits = currency.minor_digits();
        match style {
            Style::Full => writer.plain(value, digits),
            Style::NoMinor => writer.plain(value, 0),
            Style::Entry => {
                let mut whole = value.clone();
                round_half_away(&mut whole, 0);
                let mut minor = value.clone();
                round_half_away(&mut minor, -i16::from(digits));
                if to_f64(&whole) == to_f64(&minor) { writer.plain(value, 0) } else { writer.plain(value, digits) }
            }
            Style::Compact => {
                let compact = writer.compact(value.clone())?;
                let full = writer.plain(value, digits)?;
                Ok(if compact.chars().count() <= full.chars().count() { compact } else { full })
            }
        }
    }

    /// The amount in `text`: what [`Money::format`] writes in `region`, and what people type or
    /// paste.
    ///
    /// The currency's symbol, narrow symbol or ISO code may stand before or after the number, with
    /// or without a space, after a sign if there is one; anywhere else, inside the number for
    /// instance (`12$50`), it is refused. A leading `-`, `â` or `+` and accounting parentheses
    /// (`(1,234.50)`) give the sign. The number is read by [`Format::parse`] for the same region,
    /// so it reads what [`Money::format`] wrote under the same decimal and grouping marks. `Compact`
    /// text (`$1.2M`) is not read.
    ///
    /// The result is not rounded.
    ///
    /// # Errors
    ///
    /// An error for anything else, never a zero: `MoneyError::Number` for text that is not a
    /// number, and `MoneyError::Currency` for a currency mark that is repeated or not at an end.
    pub fn parse(text: &str, currency: Currency, region: &Region) -> Result<f64, MoneyError> {
        let (inner, negative) = accounting(text.trim());
        let stripped = strip_currency(inner, currency, region)?;
        let value = Format::new(region, Digits::Locale).parse(&stripped)?;
        Ok(if negative { -value.abs() } else { value })
    }

    /// The amount typed into a field: what [`Money::parse`] reads, rounded once, here, to the currency's minor unit,
    /// half away from zero (P8), so `£12,500`, `12,500`, `12500` and `12500.00` are the same amount.
    ///
    /// # Errors
    ///
    /// As [`Money::parse`]: an error for anything that is not an amount in this currency and region, never a zero.
    pub fn entry(text: &str, currency: Currency, region: &Region) -> Result<f64, MoneyError> {
        let amount = Money::parse(text, currency, region)?;
        let mut value = Decimal::try_from_f64(amount, FloatPrecision::RoundTrip).map_err(|_| MoneyError::NotFinite)?;
        round_half_away(&mut value, -i16::from(currency.minor_digits()));
        let rounded = to_f64(&value);
        Ok(if value.sign == Sign::Negative { -rounded } else { rounded })
    }
}

/// What one call of `format` needs.
struct Writer<'a> {
    locale: Locale,
    currency: Currency,
    region: &'a Region,
    format: Format,
}

impl Writer<'_> {
    /// `value` rounded to `digits` minor digits, in CLDR's pattern with `Format`'s number.
    fn plain(&self, mut value: Decimal, digits: u8) -> Result<String, MoneyError> {
        round_half_away(&mut value, -i16::from(digits));
        let cldr = self.cldr(&value, false)?;
        let (start, end) = number_span(&cldr).ok_or(MoneyError::NoData)?;
        let number = self.format.number(to_f64(&value), usize::from(digits));
        Ok([cldr.get(..start).unwrap_or(""), &number, cldr.get(end..).unwrap_or("")].concat())
    }

    /// CLDR's compact form: scaled as CLDR scales, rounded once at the precision it shows.
    fn compact(&self, value: Decimal) -> Result<String, MoneyError> {
        let marks = self.cldr_marks()?;
        let first = self.cldr(&value, true)?;
        let (start, end) = number_span(&first).ok_or(MoneyError::NoData)?;
        let (shown, places) = marks.read(first.get(start..end).unwrap_or("")).ok_or(MoneyError::NoData)?;
        // The scale CLDR chose: the power of ten between the amount and the number it shows.
        let exponent = match (to_f64(&value), shown) {
            (amount, shown) if shown > 0.0 && amount > 0.0 => (amount / shown).log10().round() as i16,
            _ => 0,
        };
        let mut scaled = value;
        scaled.absolute.multiply_pow10(-exponent);
        round_half_away(&mut scaled, -(places as i16));
        scaled.absolute.multiply_pow10(exponent);
        let again = self.cldr(&scaled, true)?;
        let (start, end) = number_span(&again).ok_or(MoneyError::NoData)?;
        let (shown, places) = marks.read(again.get(start..end).unwrap_or("")).ok_or(MoneyError::NoData)?;
        let number = self.format.number(shown, places);
        Ok([again.get(..start).unwrap_or(""), &number, again.get(end..).unwrap_or("")].concat())
    }

    /// CLDR's text for `value`, with its own marks and digits.
    fn cldr(&self, value: &Decimal, compact: bool) -> Result<String, MoneyError> {
        cldr_text(&self.locale, self.currency, self.region, value, compact)
    }

    /// The digits and marks CLDR writes numbers with in this locale, read from a probe.
    fn cldr_marks(&self) -> Result<Marks, MoneyError> {
        let value =
            Decimal::try_from_f64(1_234_567_890.5, FloatPrecision::RoundTrip).map_err(|_| MoneyError::NoData)?;
        let text = cldr_text(&self.locale, Currency::USD, self.region, &value, false)?;
        let (start, end) = number_span(&text).ok_or(MoneyError::NoData)?;
        let span: Vec<char> = text.get(start..end).unwrap_or("").chars().filter(|c| !is_mark(*c)).collect();
        let digits: Vec<char> = span.iter().copied().filter(|c| c.is_numeric()).collect();
        let others: Vec<char> = span.iter().copied().filter(|c| !c.is_numeric()).collect();
        // 1234567890.50: the digits in order, then the marks: the grouping mark first, the decimal last.
        let zero = digits.get(9).copied().ok_or(MoneyError::NoData)?;
        let decimal = others.last().copied().ok_or(MoneyError::NoData)?;
        let group = others.first().copied().filter(|g| *g != decimal);
        let mut table = [zero; 10];
        for (value, slot) in table.iter_mut().enumerate() {
            let at = if value == 0 { 9 } else { value - 1 };
            *slot = digits.get(at).copied().unwrap_or(zero);
        }
        Ok(Marks { digits: table, decimal, group })
    }
}

/// How CLDR writes the number in a locale.
struct Marks {
    /// The character for each digit 0 to 9.
    digits: [char; 10],
    decimal: char,
    group: Option<char>,
}

impl Marks {
    /// The number a CLDR number text shows, and how many places follow its decimal mark.
    fn read(&self, text: &str) -> Option<(f64, usize)> {
        let mut plain = String::new();
        let mut places = None;
        for c in text.chars().filter(|c| !is_mark(*c)) {
            if let Some(value) = self.digits.iter().position(|d| *d == c) {
                plain.push(char::from_digit(u32::try_from(value).ok()?, 10)?);
                places = places.map(|p| p + 1);
            } else if c == self.decimal && places.is_none() {
                plain.push('.');
                places = Some(0);
            } else if Some(c) != self.group {
                return None;
            }
        }
        Some((plain.parse().ok()?, places.unwrap_or(0)))
    }
}

/// The part of CLDR's text that is the number: from its first digit to its last.
fn number_span(text: &str) -> Option<(usize, usize)> {
    let start = text.char_indices().find(|(_, c)| c.is_numeric())?.0;
    let (at, last) = text.char_indices().rev().find(|(_, c)| c.is_numeric())?;
    Some((start, at + last.len_utf8()))
}

/// Left-to-right and right-to-left marks and isolates, and the Arabic letter mark.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{61c}' | '\u{2066}'..='\u{2069}' | '\u{202a}'..='\u{202e}')
}

/// Rounds half away from zero at `position` (`-2` is hundredths), once; an amount that rounds to
/// zero loses its minus sign.
fn round_half_away(value: &mut Decimal, position: i16) {
    value.round_with_mode(position, SignedRoundingMode::Unsigned(UnsignedRoundingMode::HalfExpand));
    if value.absolute.is_zero() {
        value.sign = Sign::None;
    }
}

/// The size of `value`, as an `f64` that writes back to the same digits.
fn to_f64(value: &Decimal) -> f64 {
    value.absolute.to_string().parse().unwrap_or(0.0)
}

/// `(1,234.50)` is minus 1,234.50.
fn accounting(text: &str) -> (&str, bool) {
    match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) => (inner, true),
        None => (text, false),
    }
}

fn is_gap(c: char) -> bool {
    c.is_whitespace() || is_mark(c)
}

fn is_sign(c: char) -> bool {
    matches!(c, '-' | '\u{2212}' | '\u{ff0d}' | '+' | '\u{ff0b}')
}

/// The text without the currency's mark, which must stand at one end of the number, after its sign
/// if it has one, with only spacing between. A mark anywhere else, or a second one, is refused.
fn strip_currency(text: &str, currency: Currency, region: &Region) -> Result<String, MoneyError> {
    // Bidi marks inside a symbol (the Arabic dinar sign ends in one) are spacing, as in the text.
    let mut marks = [currency.symbol(region), currency.narrow_symbol(region), currency.code().to_owned()]
        .map(|m| m.chars().filter(|c| !is_mark(*c)).collect::<String>());
    marks.sort_by_key(|m| std::cmp::Reverse(m.chars().count()));
    let marks: Vec<&str> = marks.iter().map(String::as_str).filter(|m| !m.is_empty()).collect();
    let text = text.trim_matches(is_gap);
    let lead_len = text.chars().take_while(|c| is_gap(*c) || is_sign(*c)).map(char::len_utf8).sum();
    let (lead, body) = text.split_at(lead_len);
    let body = body.trim_end_matches(is_gap);
    let rest = marks
        .iter()
        .find_map(|m| body.strip_prefix(m).or_else(|| body.strip_suffix(m)))
        .unwrap_or(body)
        .trim_matches(is_gap);
    if marks.iter().any(|m| rest.contains(m) || lead.contains(m)) {
        return Err(MoneyError::Currency);
    }
    Ok([lead.trim_end_matches(is_gap), rest].concat())
}

/// CLDR's text for `value`, with its own marks and digits.
fn cldr_text(
    locale: &Locale,
    currency: Currency,
    region: &Region,
    value: &Decimal,
    compact: bool,
) -> Result<String, MoneyError> {
    let code: CurrencyType = currency.icu().ok_or(MoneyError::NoData)?;
    let preferences: CurrencyFormatterPreferences = locale.into();
    let options = CurrencyFormatterOptions::default();
    // A currency CLDR has no symbol for is written with its code; asking for the symbol anyway
    // makes the data provider log a warning on every call.
    let symbol = currency.symbol_data(region, false).is_some();
    let text = if compact {
        let formatter = if symbol {
            CurrencyFormatter::try_new_compact_symbol(preferences, code, options)
        } else {
            CurrencyFormatter::try_new_compact_code(preferences, code, options)
        };
        formatter.map(|f| f.format_fixed_decimal(value).to_string())
    } else {
        let formatter = if symbol {
            CurrencyFormatter::try_new_symbol(preferences, code, options)
        } else {
            CurrencyFormatter::try_new_code(preferences, code, options)
        };
        formatter.map(|f| f.format_fixed_decimal(value).to_string())
    };
    text.map_err(|_| MoneyError::NoData)
}
