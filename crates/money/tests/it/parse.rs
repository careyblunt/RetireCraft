use craft::i18n::Region;
use retirecraft_money::{Currency, Money, MoneyError, Style};

use crate::{currencies, regions};

/// What the formatter wrote, with its mark swapped for each form a person may type, in each place.
#[test]
fn the_symbol_may_be_left_out_or_come_in_any_of_its_forms() {
    for region in regions() {
        for currency in currencies() {
            let written = Money::format(1234.5, currency, &region, Style::Full).unwrap();
            let want = Money::parse(&written, currency, &region).unwrap();
            let number = written.replace(&currency.symbol(&region), "");
            let number = number.trim_matches(|c: char| c.is_whitespace());
            assert_eq!(Money::parse(number, currency, &region), Ok(want), "bare number {number:?}");
            for mark in [currency.symbol(&region), currency.narrow_symbol(&region), currency.code().to_owned()] {
                for typed in [
                    format!("{mark}{number}"),
                    format!("{mark} {number}"),
                    format!("{number} {mark}"),
                    format!("{number}{mark}"),
                ] {
                    assert_eq!(Money::parse(&typed, currency, &region), Ok(want), "{typed:?} in {}", region.numbers);
                }
            }
        }
    }
}

#[test]
fn accounting_parentheses_and_every_minus_give_the_negative() {
    let region = Region::from_tag("en-US");
    let c = Currency::USD;
    let positive = Money::parse("$1,234.50", c, &region).unwrap();
    for typed in
        ["-$1,234.50", "$-1,234.50", "\u{2212}$1,234.50", "-1,234.50", "($1,234.50)", "(1,234.50)", "- $ 1,234.50"]
    {
        assert_eq!(Money::parse(typed, c, &region).unwrap(), -positive, "{typed:?}");
    }
    assert_eq!(Money::parse("+$1,234.50", c, &region).unwrap(), positive);
}

#[test]
fn a_refusal_is_an_error_not_a_zero() {
    let region = Region::from_tag("en-US");
    let too_large = format!("1{}", "0".repeat(400));
    for typed in [
        "",
        " ",
        "$",
        "US",
        "USD",
        "-",
        "()",
        "abc",
        "$abc",
        "1.2.3",
        "1,2,3",
        "$$5",
        "USD 5 USD",
        "NaN",
        "inf",
        "1e5",
        "5%",
        "\u{a3}5",
        "\u{20ac}5",
        &too_large,
    ] {
        assert!(
            Money::parse(typed, Currency::USD, &region).is_err(),
            "{:?} was read",
            typed.chars().take(20).collect::<String>()
        );
    }
    assert_eq!(Money::parse("$$5", Currency::USD, &region), Err(MoneyError::Currency));
}

#[test]
fn another_currencys_symbol_is_not_read_as_this_one() {
    for region in regions() {
        let other = Money::format(5.0, Currency::GBP, &region, Style::Full).unwrap();
        // A mark both currencies share (`$`) could be read; any other must be refused.
        let usd = Currency::USD;
        if !other.contains(&usd.symbol(&region)) && !other.contains(&usd.narrow_symbol(&region)) {
            assert!(Money::parse(&other, usd, &region).is_err(), "{other:?} in {}", region.numbers);
        }
    }
}

#[test]
fn a_currency_code_must_be_three_letters() {
    for bad in ["", "US", "USDD", "U$D", "1SD", "\u{dc}SD", "   ", "us d"] {
        assert!(matches!(Currency::from_code(bad), Err(MoneyError::BadCurrencyCode(_))), "{bad:?}");
    }
    assert_eq!(Currency::from_code("usd"), Ok(Currency::USD));
}

#[test]
fn a_region_that_is_not_a_language_tag_is_an_error() {
    let region = Region { numbers: "not a tag!".to_owned(), ..Region::default() };
    assert!(matches!(Money::format(1.0, Currency::USD, &region, Style::Full), Err(MoneyError::BadLocale(_))));
}

/// A mark stands before or after the number, after a sign, with only spacing between; a typo like
/// `12$50` must not become 1,250.
#[test]
fn a_currency_mark_inside_the_number_is_refused() {
    let region = Region::from_tag("en-US");
    for typed in ["12$50", "1$234", "5USD0", "$5$", "$12$50", "-12$50", "(1$2)", "1,2$34.50", "5 $ 0", "US$12$50"] {
        assert!(Money::parse(typed, Currency::USD, &region).is_err(), "{typed:?} was read");
    }
    assert_eq!(Money::parse("12$50", Currency::USD, &region), Err(MoneyError::Currency));
    assert_eq!(Money::parse("5USD0", Currency::USD, &region), Err(MoneyError::Currency));
}

/// What a person types into a money field is one amount with or without the symbol, the grouping and the minor
/// units written out, and a fraction of the minor unit is rounded away, once, at entry (P8).
#[test]
fn every_form_typed_into_a_field_is_the_same_amount() {
    let region = Region::from_tag("en-GB");
    let entry = |typed: &str| Money::entry(typed, Currency::GBP, &region);
    let want = entry("12500").unwrap();
    for typed in ["\u{a3}12,500", "12,500", "12500.00", "GBP 12,500", " \u{a3}12500 ", "12,500.004", "12499.995"] {
        assert_eq!(entry(typed), Ok(want), "{typed:?}");
    }
    assert!(entry("\u{a3}12,500.01").unwrap() > want, "a minor unit is kept");
    assert_eq!(entry("-0.005"), entry("-0.01"), "a half rounds away from zero");
    let yen = Region::from_tag("ja-JP");
    assert_eq!(Money::entry("1,234.5", Currency::JPY, &yen), Money::entry("1235", Currency::JPY, &yen), "to whole yen");
}

/// What is no amount is refused when typed into a field, never read as a zero.
#[test]
fn a_field_refuses_what_is_no_amount() {
    let region = Region::from_tag("en-GB");
    for typed in ["", "twelve", "\u{a3}", "12\u{a3}500", "\u{20ac}5", "$5", "1.2.3", "\u{a3}\u{a3}5"] {
        assert!(Money::entry(typed, Currency::GBP, &region).is_err(), "{typed:?} was read");
    }
}
