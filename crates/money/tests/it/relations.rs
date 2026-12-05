//! What must hold between the strings `Money::format` writes and the amounts behind them.

use craft::i18n::{Digits, Format, Region};
use retirecraft_money::{Currency, Money, MoneyError, Style};

use crate::{AMOUNTS, currencies, overridden, regions};

fn minor_unit(digits: u8) -> f64 {
    10f64.powi(-i32::from(digits))
}

#[test]
fn full_reads_back_within_the_minor_unit() {
    for region in regions() {
        for currency in currencies() {
            for &amount in AMOUNTS.iter().chain(&[-12.345, -85_000.0, -1_234_567.891]) {
                let text = Money::format(amount, currency, &region, Style::Full).unwrap();
                let back = Money::parse(&text, currency, &region)
                    .unwrap_or_else(|e| panic!("{text:?} in {}: {e}", region.numbers));
                let tolerance = minor_unit(currency.minor_digits()) / 2.0 + amount.abs() * 1e-12;
                assert!(
                    (back - amount).abs() <= tolerance,
                    "{amount} -> {text:?} -> {back} ({currency} in {})",
                    region.numbers
                );
            }
        }
    }
}

#[test]
fn no_minor_reads_back_within_half_a_unit() {
    for region in regions() {
        for currency in currencies() {
            for &amount in AMOUNTS.iter().chain(&[-12.345, -1_234_567.891]) {
                let text = Money::format(amount, currency, &region, Style::NoMinor).unwrap();
                let back = Money::parse(&text, currency, &region)
                    .unwrap_or_else(|e| panic!("{text:?} in {}: {e}", region.numbers));
                assert!((back - amount).abs() <= 0.5 + amount.abs() * 1e-12, "{amount} -> {text:?} -> {back}");
                assert_eq!(back, back.round(), "whole units only: {text:?}");
            }
        }
    }
}

/// Compact text drops digits, so it can't come back exactly. Reading it must either refuse or
/// give a value as close as the text shows; it must never give another amount.
#[test]
fn compact_reads_back_close_or_is_refused() {
    for region in regions() {
        for currency in currencies() {
            for &amount in AMOUNTS {
                let text = Money::format(amount, currency, &region, Style::Compact).unwrap();
                if let Ok(back) = Money::parse(&text, currency, &region) {
                    assert!((back - amount).abs() <= amount.abs() * 0.06 + 1.0, "{amount} -> {text:?} -> {back}");
                }
            }
        }
    }
}

#[test]
fn compact_is_never_longer_than_full() {
    for region in regions() {
        for currency in currencies() {
            for &amount in AMOUNTS.iter().chain(&[-85_000.0, -1_234_567.891]) {
                let compact = Money::format(amount, currency, &region, Style::Compact).unwrap();
                let full = Money::format(amount, currency, &region, Style::Full).unwrap();
                assert!(
                    compact.chars().count() <= full.chars().count(),
                    "{amount} {currency} in {}: {compact:?} vs {full:?}",
                    region.numbers
                );
            }
        }
    }
}

/// CLDR's pattern for a negative can differ from the positive one in more than the sign (Swiss
/// German drops the space after the symbol), so spacing is not compared.
fn without_sign_and_spacing(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '\u{2212}' | '\u{61c}' | '\u{200e}' | '\u{200f}'))
        .collect()
}

#[test]
fn a_negative_differs_from_its_positive_only_in_the_sign() {
    for region in regions() {
        for currency in currencies() {
            for &amount in AMOUNTS.iter().filter(|a| **a > 0.0) {
                for style in [Style::Full, Style::NoMinor, Style::Compact] {
                    let positive = Money::format(amount, currency, &region, style).unwrap();
                    let negative = Money::format(-amount, currency, &region, style).unwrap();
                    if positive == negative {
                        // Rounded to zero, where no sign is written; the digits must all be zero.
                        assert!(
                            positive.chars().filter(|c| c.is_numeric()).all(|c| c.to_digit(10).is_none_or(|d| d == 0))
                        );
                        continue;
                    }
                    assert_eq!(
                        without_sign_and_spacing(&positive),
                        without_sign_and_spacing(&negative),
                        "{amount} {style:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn an_amount_that_rounds_to_zero_has_no_sign() {
    for region in regions() {
        for currency in currencies() {
            for style in [Style::Full, Style::NoMinor] {
                let zero = Money::format(0.0, currency, &region, style).unwrap();
                let tiny = Money::format(-0.0001, currency, &region, style).unwrap();
                assert_eq!(zero, tiny, "{currency} {style:?} in {}", region.numbers);
            }
        }
    }
}

#[test]
fn the_minor_unit_decides_how_many_digits_follow_the_decimal_mark() {
    for region in regions() {
        for currency in currencies() {
            let digits = |style| {
                Money::format(0.0, currency, &region, style).unwrap().chars().filter(|c| c.is_numeric()).count()
            };
            assert_eq!(
                digits(Style::Full),
                1 + usize::from(currency.minor_digits()),
                "{currency} in {}",
                region.numbers
            );
            assert_eq!(digits(Style::NoMinor), 1, "{currency} in {}", region.numbers);
        }
    }
}

/// Rounding happens once: writing what was written gives the same text.
#[test]
fn formatting_is_a_fixed_point_of_reading() {
    for region in regions() {
        for currency in currencies() {
            for &amount in AMOUNTS {
                for style in [Style::Full, Style::NoMinor] {
                    let text = Money::format(amount, currency, &region, style).unwrap();
                    let again =
                        Money::format(Money::parse(&text, currency, &region).unwrap(), currency, &region, style)
                            .unwrap();
                    assert_eq!(text, again);
                }
            }
        }
    }
}

#[test]
fn amounts_that_are_not_numbers_are_refused() {
    for region in regions() {
        for currency in currencies() {
            for amount in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                for style in [Style::Full, Style::NoMinor, Style::Compact] {
                    assert_eq!(Money::format(amount, currency, &region, style), Err(MoneyError::NotFinite));
                }
            }
        }
    }
}

#[test]
fn the_extremes_of_f64_do_not_panic() {
    let region = craft::i18n::Region::from_tag("en-US");
    for amount in [f64::MAX, f64::MIN, f64::MIN_POSITIVE, 5e-324, 1e300] {
        for style in [Style::Full, Style::NoMinor, Style::Compact] {
            let _ = Money::format(amount, Currency::USD, &region, style);
        }
    }
}

/// The number between CLDR's symbol and sign is the one `Format` writes for the same region, the
/// overrides included, so money and plain numbers agree on one screen (docs/07 §12.3).
#[test]
fn the_number_is_the_one_format_writes() {
    for region in regions() {
        let format = Format::new(&region, Digits::Locale);
        for currency in currencies() {
            let digits = usize::from(currency.minor_digits());
            for amount in [1_234_567.25, 1234.0, 0.25, 98_765_432.75] {
                let full = Money::format(amount, currency, &region, Style::Full).unwrap();
                assert!(
                    full.contains(&format.number(amount, digits)),
                    "{full:?} in {:?} {:?}",
                    region.numbers,
                    region.decimal
                );
                let whole = Money::format(amount, currency, &region, Style::NoMinor).unwrap();
                assert!(
                    whole.contains(&format.number(amount.round(), 0)),
                    "{whole:?} in {:?} {:?}",
                    region.numbers,
                    region.decimal
                );
            }
        }
    }
}

/// Half away from zero (P8), at 0, 2 and 3 minor digits, for positive and negative amounts.
#[test]
fn halves_round_away_from_zero() {
    let region = Region::from_tag("en-US");
    for code in ["JPY", "USD", "KWD"] {
        let currency = Currency::from_code(code).unwrap();
        let unit = minor_unit(currency.minor_digits());
        for k in 0..6 {
            for sign in [1.0, -1.0] {
                let half = sign * (f64::from(k) + 0.5) * unit;
                let text = Money::format(half, currency, &region, Style::Full).unwrap();
                let back = Money::parse(&text, currency, &region).unwrap();
                let want = sign * f64::from(k + 1) * unit;
                assert!((back - want).abs() < unit / 10.0, "{half} -> {text:?} -> {back}, wanted {want}");
            }
        }
    }
    for currency in currencies() {
        for k in 0..6 {
            for sign in [1.0, -1.0] {
                let half = sign * (f64::from(k) + 0.5);
                let text = Money::format(half, currency, &region, Style::NoMinor).unwrap();
                let back = Money::parse(&text, currency, &region).unwrap();
                assert_eq!(back, sign * f64::from(k + 1), "{half} -> {text:?}");
            }
        }
    }
}

/// Compact rounds once, at the precision it shows, after scaling: a value just under a rounding
/// boundary is written as the lower neighbour, a half as the upper, however many digits follow.
/// Regions whose compact form shows tenths of millions (`1.3M`).
#[test]
fn compact_rounds_once_at_the_displayed_precision() {
    let millions = ["en-US", "en-GB", "de-DE", "fr-FR"].map(Region::from_tag);
    for region in millions.into_iter().chain(overridden().into_iter().take(1)) {
        let compact = |amount: f64| Money::format(amount, Currency::USD, &region, Style::Compact).unwrap();
        assert_eq!(compact(1_349_999.995), compact(1_300_000.0), "{}", region.numbers);
        assert_ne!(compact(1_349_999.995), compact(1_400_000.0), "{}", region.numbers);
        assert_eq!(compact(1_350_000.0), compact(1_400_000.0), "{}", region.numbers);
        assert_eq!(compact(-1_250_000.0), compact(-1_300_000.0), "{}", region.numbers);
    }
}

/// Under en-US, 13,499.995 shows as thousands, so it rounds once to the whole thousand.
#[test]
fn compact_thousands_round_once() {
    let region = Region::from_tag("en-US");
    let compact = |amount: f64| Money::format(amount, Currency::USD, &region, Style::Compact).unwrap();
    assert_eq!(compact(13_499.995), compact(13_000.0));
    assert_eq!(compact(13_500.0), compact(14_000.0));
}

/// A field writes the minor units only when the amount has any, and what it writes reads back as the amount it holds.
#[test]
fn entry_writes_the_minor_units_only_when_the_amount_has_them() {
    for region in regions() {
        for currency in currencies() {
            for &amount in AMOUNTS {
                let text = Money::format(amount, currency, &region, Style::Entry).unwrap();
                let full = Money::format(amount, currency, &region, Style::Full).unwrap();
                let held = Money::entry(&full, currency, &region).unwrap();
                assert_eq!(Money::entry(&text, currency, &region), Ok(held), "{text:?} in {}", region.numbers);
                let whole = held.fract() == 0.0;
                let other = Money::format(amount, currency, &region, if whole { Style::NoMinor } else { Style::Full });
                assert_eq!(Ok(text), other, "{currency} {amount} in {}", region.numbers);
            }
        }
    }
}
