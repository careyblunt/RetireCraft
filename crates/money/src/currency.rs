use std::fmt;

use craft::i18n::Region;
use icu_experimental::dimension::currency::CurrencyType;
use icu_experimental::dimension::provider::currency::fractions::CurrencyFractionsV1;
use icu_experimental::dimension::provider::currency::symbols::CurrencySymbolsV1;
use icu_locale_core::Locale;
use icu_provider::prelude::*;

use crate::error::MoneyError;

/// An ISO 4217 currency: its code, and from CLDR its minor-unit digits and its symbols.
///
/// Any three-letter code is accepted. CLDR lists minor-unit digits only for the currencies that
/// differ from two (`JPY` 0, `KWD` 3), so the digits of a code it does not know are two, and a
/// symbol it does not know is the code.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Currency {
    code: [u8; 3],
}

impl Currency {
    /// US dollar.
    pub const USD: Currency = Currency { code: *b"USD" };
    /// Pound sterling.
    pub const GBP: Currency = Currency { code: *b"GBP" };
    /// Euro.
    pub const EUR: Currency = Currency { code: *b"EUR" };
    /// Canadian dollar.
    pub const CAD: Currency = Currency { code: *b"CAD" };
    /// Australian dollar.
    pub const AUD: Currency = Currency { code: *b"AUD" };
    /// Japanese yen, a currency with no minor unit.
    pub const JPY: Currency = Currency { code: *b"JPY" };

    /// The currency an ISO 4217 code names; letters are case-insensitive.
    ///
    /// # Errors
    ///
    /// `MoneyError::BadCurrencyCode` unless the code is three ASCII letters.
    pub fn from_code(code: &str) -> Result<Currency, MoneyError> {
        let bytes = code.as_bytes();
        match <[u8; 3]>::try_from(bytes) {
            Ok(mut code) if code.iter().all(u8::is_ascii_alphabetic) => {
                code.make_ascii_uppercase();
                Ok(Currency { code })
            }
            _ => Err(MoneyError::BadCurrencyCode(code.chars().take(16).collect())),
        }
    }

    /// The ISO 4217 code, upper case (`USD`).
    pub fn code(&self) -> &str {
        // Three ASCII letters by construction; the empty fallback is never reached.
        std::str::from_utf8(&self.code).unwrap_or("")
    }

    /// The digits after the decimal mark in the currency's minor unit (CLDR's supplemental
    /// currency data): 2 for `USD`, 0 for `JPY`, 3 for `KWD`.
    pub fn minor_digits(&self) -> u8 {
        let payload: Option<DataPayload<CurrencyFractionsV1>> =
            icu_experimental::provider::Baked.load(Default::default()).ok().map(|r| r.payload);
        match (payload, self.icu()) {
            (Some(fractions), Some(currency)) => fractions.get().resolve(currency).digits,
            _ => 2,
        }
    }

    /// The symbol `region`'s number locale uses (`$` in the United States, `US$` in Canada), or
    /// the ISO code when CLDR has none.
    pub fn symbol(&self, region: &Region) -> String {
        self.symbol_of(region, false)
    }

    /// The narrow symbol (`$` for every dollar), or the ISO code when CLDR has none.
    pub fn narrow_symbol(&self, region: &Region) -> String {
        self.symbol_of(region, true)
    }

    fn symbol_of(&self, region: &Region, narrow: bool) -> String {
        self.symbol_data(region, narrow).unwrap_or_else(|| self.code().to_owned())
    }

    /// The symbol CLDR has for the region, if it has one.
    pub(crate) fn symbol_data(&self, region: &Region, narrow: bool) -> Option<String> {
        (|| {
            let locale = Locale::try_from_str(&region.numbers).ok()?;
            let currency = self.icu()?;
            let width = if narrow { CurrencySymbolsV1::NARROW } else { CurrencySymbolsV1::SHORT };
            let mut buffer = Default::default();
            let attributes = CurrencySymbolsV1::make_attributes(currency, width, &mut buffer);
            let data_locale = DataLocale::from(&locale);
            let response = DataProvider::<CurrencySymbolsV1>::load(
                &icu_experimental::provider::Baked,
                DataRequest {
                    id: DataIdentifierBorrowed::for_marker_attributes_and_locale(attributes, &data_locale),
                    metadata: {
                        let mut m = DataRequestMetadata::default();
                        m.silent = true;
                        m
                    },
                },
            )
            .ok()?;
            Some(response.payload.get().as_str().to_owned())
        })()
    }

    pub(crate) fn icu(&self) -> Option<CurrencyType> {
        self.code().parse().ok()
    }
}

impl fmt::Debug for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Currency({})", self.code())
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
