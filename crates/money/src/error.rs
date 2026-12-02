use std::fmt;

use craft::i18n::NumberError;

/// Why an amount could not be written or read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoneyError {
    /// An ISO 4217 code is three ASCII letters.
    BadCurrencyCode(String),
    /// The amount to write is NaN or infinite.
    NotFinite,
    /// The region's number locale is not a valid language tag.
    BadLocale(String),
    /// CLDR has no data to write this amount with.
    NoData,
    /// The text is not an amount in this currency and region.
    Number(NumberError),
    /// More than one currency symbol or code, or one in the wrong place.
    Currency,
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoneyError::BadCurrencyCode(code) => write!(f, "{code:?} is not an ISO 4217 currency code"),
            MoneyError::NotFinite => write!(f, "the amount is not a finite number"),
            MoneyError::BadLocale(tag) => write!(f, "{tag:?} is not a language tag"),
            MoneyError::NoData => write!(f, "no CLDR currency data to write this amount"),
            MoneyError::Number(e) => write!(f, "not an amount: {e}"),
            MoneyError::Currency => write!(f, "misplaced or repeated currency symbol"),
        }
    }
}

impl std::error::Error for MoneyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MoneyError::Number(e) => Some(e),
            _ => None,
        }
    }
}

impl From<NumberError> for MoneyError {
    fn from(e: NumberError) -> Self {
        MoneyError::Number(e)
    }
}
