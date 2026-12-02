//! The four tax invariants of docs/07 §6.2 over a grid of incomes, rates and period lengths, and
//! the relation between a target's room and the margin.

use retirecraft_core::{Character, Margin};
use retirecraft_flat::FlatPack;

use crate::fixture::{band, ctx, income, people, rules_at};

const RATES: &[f64] = &[0.0, 0.05, 0.2, 0.5, 1.0];
const FRACTIONS: &[f64] = &[1.0, 0.5, 0.25];
const CHARACTERS: &[Character] = &[
    Character::Earnings,
    Character::PensionTaxable,
    Character::Interest,
    Character::Dividends,
    Character::RealisedGain,
    Character::StatePension,
];

/// Incomes from nothing to several times the band, with points on and either side of it.
fn grid(band: f64) -> Vec<f64> {
    let mut points: Vec<f64> = (0..=60).map(|i| f64::from(i) * band / 12.0).collect();
    points.extend([band * 0.999, band, band * 1.001, band * 0.5 + 0.37]);
    points.sort_by(f64::total_cmp);
    points
}

fn tax_and_margin(rate: f64, fraction: f64, character: &Character, amount: f64) -> (f64, Margin) {
    let pack = FlatPack::new();
    let rules = rules_at(&pack, rate);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let result = rules.tax(&ctx(&state, &alive, fraction), &income(&[("a", character.clone(), amount)]));
    let margin = result.margins.get("a").copied().unwrap_or(Margin { marginal_rate: f64::NAN, next_threshold: None });
    (result.total, margin)
}

#[test]
fn tax_is_never_negative_and_never_falls_as_income_rises() {
    let b = band(&FlatPack::new());
    for &rate in RATES {
        for &fraction in FRACTIONS {
            for character in CHARACTERS {
                let mut previous = 0.0;
                for amount in grid(b) {
                    let (tax, _) = tax_and_margin(rate, fraction, character, amount);
                    assert!(tax >= 0.0, "negative tax {tax} at {amount}");
                    assert!(tax >= previous, "tax fell from {previous} to {tax} at {amount}");
                    previous = tax;
                }
            }
        }
    }
}

#[test]
fn the_marginal_rate_matches_the_finite_difference() {
    let b = band(&FlatPack::new());
    let step = 1e-3;
    for &rate in RATES {
        for &fraction in FRACTIONS {
            for character in CHARACTERS {
                for amount in grid(b) {
                    let (tax, margin) = tax_and_margin(rate, fraction, character, amount);
                    if margin.next_threshold.is_some_and(|t| t < 10.0 * step) {
                        continue; // the step would straddle the change of rate
                    }
                    let (higher, _) = tax_and_margin(rate, fraction, character, amount + step);
                    let slope = (higher - tax) / step;
                    assert!(
                        (slope - margin.marginal_rate).abs() < 1e-6,
                        "slope {slope} against marginal rate {} at {amount}",
                        margin.marginal_rate
                    );
                }
            }
        }
    }
}

#[test]
fn the_marginal_rate_changes_at_the_next_threshold_and_not_before() {
    let b = band(&FlatPack::new());
    let character = Character::PensionTaxable;
    for &rate in RATES {
        for &fraction in FRACTIONS {
            for amount in grid(b) {
                let (_, margin) = tax_and_margin(rate, fraction, &character, amount);
                match margin.next_threshold {
                    Some(t) => {
                        assert!(t > 0.0, "a threshold of {t} is not ahead of {amount}");
                        let (_, before) = tax_and_margin(rate, fraction, &character, amount + t * 0.999);
                        let (_, at) = tax_and_margin(rate, fraction, &character, amount + t);
                        assert_eq!(before.marginal_rate, margin.marginal_rate);
                        assert_ne!(at.marginal_rate, margin.marginal_rate);
                    }
                    None => {
                        let (_, far) = tax_and_margin(rate, fraction, &character, amount + 100.0 * b);
                        assert_eq!(far.marginal_rate, margin.marginal_rate, "the rate changes with no threshold named");
                    }
                }
            }
        }
    }
}

#[test]
fn income_that_is_free_of_tax_changes_nothing() {
    let rules = rules_at(&FlatPack::new(), 0.4);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let b = band(&FlatPack::new());
    let taxed = rules.tax(&ctx(&state, &alive, 1.0), &income(&[("a", Character::Earnings, 5.0 * b)]));
    let with_free = rules.tax(
        &ctx(&state, &alive, 1.0),
        &income(&[
            ("a", Character::Earnings, 5.0 * b),
            ("a", Character::PensionTaxFree, 9.0 * b),
            ("a", Character::TaxFree, 9.0 * b),
            ("a", Character::Windfall, 9.0 * b),
        ]),
    );
    assert_eq!(taxed.total, with_free.total);
}

#[test]
fn each_person_is_assessed_alone() {
    let rules = rules_at(&FlatPack::new(), 0.3);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let b = band(&FlatPack::new());
    let one = rules.tax(&ctx(&state, &alive, 1.0), &income(&[("a", Character::Earnings, 3.0 * b)]));
    let both = rules.tax(
        &ctx(&state, &alive, 1.0),
        &income(&[("a", Character::Earnings, 3.0 * b), ("b", Character::Earnings, 7.0 * b)]),
    );
    let tax_of = |result: &retirecraft_core::TaxResult, who: &str| -> f64 {
        result.lines.iter().filter(|l| l.person.as_deref() == Some(who)).map(|l| l.amount).sum()
    };
    assert_eq!(tax_of(&one, "a"), tax_of(&both, "a"));
    assert!(tax_of(&both, "b") > tax_of(&both, "a"));
    assert_eq!(both.total, tax_of(&both, "a") + tax_of(&both, "b"));
}

#[test]
fn a_loss_never_reduces_other_income_and_a_gain_is_taxed_like_income() {
    let rules = rules_at(&FlatPack::new(), 0.3);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let b = band(&FlatPack::new());
    let c = ctx(&state, &alive, 1.0);
    let earned = rules.tax(&c, &income(&[("a", Character::Earnings, 4.0 * b)])).total;
    let with_loss =
        rules.tax(&c, &income(&[("a", Character::Earnings, 4.0 * b), ("a", Character::RealisedGain, -2.0 * b)])).total;
    assert_eq!(earned, with_loss);
    let as_gain = rules.tax(&c, &income(&[("a", Character::RealisedGain, 4.0 * b)])).total;
    assert_eq!(earned, as_gain);
    let net =
        rules.tax(&c, &income(&[("a", Character::RealisedGain, 4.0 * b), ("a", Character::PropertyGain, -b)])).total;
    assert!(net < as_gain);
}

#[test]
fn a_higher_rate_taxes_more_and_a_shorter_period_has_a_smaller_band() {
    let b = band(&FlatPack::new());
    let (low, _) = tax_and_margin(0.1, 1.0, &Character::Earnings, 4.0 * b);
    let (high, _) = tax_and_margin(0.4, 1.0, &Character::Earnings, 4.0 * b);
    assert!(high > low);
    let (stub, _) = tax_and_margin(0.2, 0.5, &Character::Earnings, 4.0 * b);
    let (full, _) = tax_and_margin(0.2, 1.0, &Character::Earnings, 4.0 * b);
    assert!(stub > full);
}

#[test]
fn the_room_under_the_target_is_how_far_the_margin_says_the_rate_holds() {
    let pack = FlatPack::new();
    let b = band(&pack);
    let rules = rules_at(&pack, 0.25);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let c = ctx(&state, &alive, 1.0);
    let target = "flat.zero_rate_band".to_owned();
    let a = "a".to_owned();
    let mut previous = f64::INFINITY;
    for amount in grid(b) {
        let inc = income(&[("a", Character::PensionTaxable, amount)]);
        let room = rules.target_room(&c, &target, Some(&a), &inc);
        assert!(room >= 0.0);
        assert!(room <= previous, "room grew from {previous} to {room} as income rose to {amount}");
        previous = room;
        let margin = rules.tax(&c, &inc).margins.get("a").copied().expect("margin");
        assert_eq!(room, margin.next_threshold.unwrap_or(0.0));
        // Filling the room leaves no tax to pay.
        let filled = income(&[("a", Character::PensionTaxable, amount + room)]);
        if amount <= b {
            assert!(rules.tax(&c, &filled).total.abs() < 1e-9);
        }
    }
    // With no person, the household's room is everyone alive's.
    let inc = income(&[("a", Character::PensionTaxable, b * 0.25)]);
    let household = rules.target_room(&c, &target, None, &inc);
    let b_room = rules.target_room(&c, &target, Some(&"b".to_owned()), &inc);
    let a_room = rules.target_room(&c, &target, Some(&a), &inc);
    assert_eq!(household, a_room + b_room);
    assert_eq!(rules.target_room(&c, &"flat.no_such_target".to_owned(), Some(&a), &inc), 0.0);
}
