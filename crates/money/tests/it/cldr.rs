//! Strings that come from CLDR 48.2.1 (`icu_experimental_data` 0.6.0, "generated with CLDR version
//! 48.2.1"). They are the only exact strings in this crate's tests: each is what CLDR's currency
//! pattern for the region gives, which this crate must not change.

use craft::i18n::Region;
use retirecraft_money::{Currency, Money, MoneyError, Style};

fn full(amount: f64, currency: Currency, tag: &str) -> Result<String, MoneyError> {
    Money::format(amount, currency, &Region::from_tag(tag), Style::Full)
}

/// CLDR 48.2.1 `en`: `¤#,##0.00`, symbol before the number, no space.
#[test]
fn en_us_writes_the_symbol_before_the_number() {
    assert_eq!(full(1234.5, Currency::USD, "en-US"), Ok("$1,234.50".to_owned()));
    assert_eq!(full(1234.5, Currency::GBP, "en-US"), Ok("\u{a3}1,234.50".to_owned()));
}

/// CLDR 48.2.1 `de`: `#,##0.00 ¤`, a no-break space, the symbol after.
#[test]
fn de_de_writes_the_symbol_after_the_number_with_a_no_break_space() {
    assert_eq!(full(1234.5, Currency::EUR, "de-DE"), Ok("1.234,50\u{a0}\u{20ac}".to_owned()));
}

/// CLDR 48.2.1 `en-GB` has `US$` for the US dollar, and `en` has `$`.
#[test]
fn the_symbol_depends_on_the_region() {
    assert_eq!(Currency::USD.symbol(&Region::from_tag("en-GB")), "US$");
    assert_eq!(Currency::USD.symbol(&Region::from_tag("en-US")), "$");
    assert_eq!(Currency::USD.narrow_symbol(&Region::from_tag("en-GB")), "$");
}

/// CLDR 48.2.1 supplemental currency data: JPY 0 digits, USD 2, KWD 3.
#[test]
fn minor_digits_follow_cldr() {
    assert_eq!(Currency::JPY.minor_digits(), 0);
    assert_eq!(Currency::USD.minor_digits(), 2);
    assert_eq!(Currency::from_code("KWD").unwrap().minor_digits(), 3);
}

/// CLDR 48.2.1 `en` compact short: `K` and `M` after a symbol that comes first.
#[test]
fn compact_gives_the_axis_forms() {
    let en = Region::from_tag("en-US");
    assert_eq!(Money::format(1_200_000.0, Currency::USD, &en, Style::Compact).unwrap(), "$1.2M");
    assert_eq!(Money::format(850_000.0, Currency::GBP, &en, Style::Compact).unwrap(), "\u{a3}850K");
}

/// A code CLDR has no symbol for is written as the code.
#[test]
fn an_unknown_currency_is_written_with_its_code() {
    let xyz = Currency::from_code("xyz").unwrap();
    let en = Region::from_tag("en-US");
    assert_eq!(xyz.symbol(&en), "XYZ");
    assert!(Money::format(5.0, xyz, &en, Style::Full).unwrap().contains("XYZ"));
}
