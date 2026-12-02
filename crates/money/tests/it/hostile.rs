//! The sweep over typed amounts (docs/07 §14.5): truncations and damaged copies of valid text
//! must come back as an error or a finite number, never a panic or a hang.

use craft::i18n::Region;
use craft_testkit::hostile::{HammerConfig, hammer};
use retirecraft_money::{Currency, Money, Style};

#[test]
fn parsing_damaged_text_never_panics_and_never_returns_a_non_number() {
    for tag in ["en-US", "de-DE", "fr-FR", "ar-EG", "hi-IN", "ja-JP", "de-CH"] {
        let region = Region::from_tag(tag);
        for currency in [Currency::USD, Currency::EUR, Currency::JPY] {
            for style in [Style::Full, Style::NoMinor, Style::Compact] {
                for amount in [-1_234_567.89, 0.5] {
                    let Ok(seed) = Money::format(amount, currency, &region, style) else { continue };
                    let region = region.clone();
                    hammer(&HammerConfig::new("retirecraft-money parse", 300), seed.as_bytes(), move |bytes| {
                        let text = String::from_utf8_lossy(bytes);
                        if let Ok(value) = Money::parse(&text, currency, &region) {
                            assert!(value.is_finite(), "{text:?} read as {value}");
                        }
                    });
                }
            }
        }
    }
}

#[test]
fn damaged_numbers_are_formatted_or_refused() {
    hammer(&HammerConfig::new("retirecraft-money format", 300), b"-1234567.891", |bytes| {
        let amount = String::from_utf8_lossy(bytes).parse::<f64>().unwrap_or(f64::NAN);
        let region = Region::from_tag("en-US");
        let _ = Money::format(amount, Currency::USD, &region, Style::Full);
        let _ = Money::format(amount, Currency::USD, &region, Style::Compact);
    });
}

#[test]
fn marks_inside_the_number_and_their_damaged_copies_are_refused_or_finite() {
    let region = Region::from_tag("en-US");
    for seed in ["12$50", "5USD0", "$1,2$34.50", "(US$5)USD"] {
        hammer(&HammerConfig::new("retirecraft-money marks", 300), seed.as_bytes(), {
            let region = region.clone();
            move |bytes| {
                let text = String::from_utf8_lossy(bytes);
                if let Ok(value) = Money::parse(&text, Currency::USD, &region) {
                    assert!(value.is_finite(), "{text:?} read as {value}");
                }
            }
        });
    }
}
