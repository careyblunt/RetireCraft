// The port-equivalence test re-derives eelozano's draw from
// `crates/engine/src/strategies/returns.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! Tests for the return models, stress sequences and the stress price path (#28).

#[cfg(test)]
mod support {
    use rand::SeedableRng;
    use rand::rngs::ChaCha12Rng;
    use rand_distr::{Distribution, StandardNormal};
    use retirecraft_core::model::assumptions::{Correlation, ReturnShape, StrategyRates};
    use retirecraft_core::returns::{
        ResolvedStress, ReturnBasis, ReturnModel, StochasticReturns, StressReturns, StressSequence, StressStart,
    };
    use retirecraft_core::time::{FiscalYear, YearMonth};

    pub const JANUARY: FiscalYear = FiscalYear { start_month: 1 };
    pub const APRIL: FiscalYear = FiscalYear { start_month: 4 };

    pub fn ym(year: i32, month: u8) -> YearMonth {
        YearMonth { year, month }
    }

    pub fn rates(v: [f64; 5]) -> StrategyRates {
        StrategyRates {
            very_aggressive: v[0],
            aggressive: v[1],
            moderate: v[2],
            conservative: v[3],
            very_conservative: v[4],
        }
    }

    pub fn array(r: &StrategyRates) -> [f64; 5] {
        [r.very_aggressive, r.aggressive, r.moderate, r.conservative, r.very_conservative]
    }

    pub fn means() -> StrategyRates {
        rates([0.09, 0.07, 0.06, 0.04, 0.025])
    }

    pub fn spreads() -> StrategyRates {
        rates([0.20, 0.16, 0.12, 0.07, 0.03])
    }

    pub fn model(shape: ReturnShape, correlation: &Correlation, seed: u64) -> StochasticReturns {
        StochasticReturns::new(&means(), &spreads(), shape, correlation, seed).expect("a valid correlation")
    }

    pub fn draws(model: &impl ReturnModel, tier: usize, count: u64) -> Vec<f64> {
        (0..count).map(|path| array(&model.returns_for((path % 7) as usize, path))[tier]).collect()
    }

    pub fn mean_and_spread(xs: &[f64]) -> (f64, f64) {
        let n = xs.len() as f64;
        let mean = xs.iter().sum::<f64>() / n;
        let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
        (mean, var.sqrt())
    }

    pub fn correlation(a: &[f64], b: &[f64]) -> f64 {
        let (ma, sa) = mean_and_spread(a);
        let (mb, sb) = mean_and_spread(b);
        let n = a.len() as f64;
        a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum::<f64>() / (n - 1.0) / (sa * sb)
    }

    /// The standard normal the model draws first: a generator seeded by SplitMix64 of (seed, path,
    /// period), with the seed hashed on its own first (eelozano's mix did not, see `returns.rs`).
    pub fn eelozano_shock(seed: u64, path: u64, period: u64) -> f64 {
        fn splitmix64(mut x: u64) -> u64 {
            x = x.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^ (z >> 31)
        }
        let mut rng = ChaCha12Rng::seed_from_u64(splitmix64(splitmix64(splitmix64(seed) ^ path) ^ period));
        StandardNormal.sample(&mut rng)
    }

    pub fn stress(start: YearMonth, years: u32, returns: StressReturns, basis: ReturnBasis) -> ResolvedStress {
        ResolvedStress {
            sequence: StressSequence {
                name: "test".to_owned(),
                enabled: true,
                start: StressStart::Offset(0),
                years,
                returns,
                basis,
                inflation: None,
            },
            start,
        }
    }
}

use retirecraft_core::model::assumptions::{Correlation, DeterministicRate, ReturnShape};
use retirecraft_core::model::price_level::{PriceCurve, PriceLevel, PricePath};
use retirecraft_core::returns::{
    FixedReturns, ReturnBasis, ReturnModel, ScriptedReturns, StochasticReturns, StressReturns, deterministic_rate,
    deterministic_rates, stress_price_level,
};
use support::{
    APRIL, JANUARY, array, correlation, draws, eelozano_shock, mean_and_spread, means, model, rates, spreads, stress,
    ym,
};

const SAMPLES: u64 = 40_000;
const PINNED: [f64; 3] = [-0.7150667417793783, -0.9123125308586888, -0.39897230482480317];

#[test]
fn both_shapes_keep_the_inputs_mean_and_spread() {
    for shape in [ReturnShape::Normal, ReturnShape::LogNormal] {
        let m = model(shape, &Correlation::Uniform(0.5), 7);
        for (tier, (mu, sigma)) in array(&means()).into_iter().zip(array(&spreads())).enumerate() {
            let (mean, spread) = mean_and_spread(&draws(&m, tier, SAMPLES));
            // Five standard errors of the mean; 4% of the spread (about 10 standard errors).
            assert!((mean - mu).abs() < 5.0 * sigma / (SAMPLES as f64).sqrt(), "{shape:?} tier {tier} mean {mean}");
            assert!((spread / sigma - 1.0).abs() < 0.04, "{shape:?} tier {tier} spread {spread}");
        }
    }
}

#[test]
fn the_two_shapes_differ_in_shape_only() {
    let normal = draws(&model(ReturnShape::Normal, &Correlation::Uniform(1.0), 3), 0, SAMPLES);
    let log = draws(&model(ReturnShape::LogNormal, &Correlation::Uniform(1.0), 3), 0, SAMPLES);
    // The same shocks drive both; the log-normal never loses more than everything and is skewed up.
    assert!(log.iter().all(|r| *r > -1.0));
    let skew = |xs: &[f64]| {
        let (m, s) = mean_and_spread(xs);
        xs.iter().map(|x| ((x - m) / s).powi(3)).sum::<f64>() / xs.len() as f64
    };
    assert!(skew(&log) > skew(&normal) + 0.3);
    // The median of the log-normal is the deterministic `Median` rate, below the mean.
    let mut sorted = log.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    let expected = deterministic_rate(0.09, 0.20, DeterministicRate::Median);
    assert!((median - expected).abs() < 0.005, "median {median} vs {expected}");
}

#[test]
fn deterministic_rate_median_sits_below_the_arithmetic_mean() {
    let (mean, spread) = (0.07, 0.15);
    let median = deterministic_rate(mean, spread, DeterministicRate::Median);
    assert_eq!(deterministic_rate(mean, spread, DeterministicRate::Arithmetic), mean);
    assert!(median < mean && median > mean - spread * spread);
    assert!((deterministic_rate(mean, 0.0, DeterministicRate::Median) - mean).abs() < 1e-12);
    let all = deterministic_rates(&means(), &spreads(), DeterministicRate::Median);
    assert!(array(&all).iter().zip(array(&means())).all(|(m, a)| *m < a));
    // A rate at or below total loss has no log-normal; the deterministic line is a total loss.
    assert_eq!(deterministic_rate(-1.0, 0.1, DeterministicRate::Median), -1.0);
}

#[test]
fn full_correlation_moves_every_tier_on_the_shock_eelozano_drew() {
    let m = model(ReturnShape::Normal, &Correlation::Uniform(1.0), 42);
    let (mu, sigma) = (array(&means()), array(&spreads()));
    for path in 0..20 {
        for period in 0..10 {
            let got = array(&m.returns_for(period, path));
            let shock = eelozano_shock(42, path, period as u64);
            for tier in 0..5 {
                // eelozano's annual draw: `(1+μ)^1 − 1 + σ·√1·shock`. Equal to ours within rounding.
                let eelozano = (1.0 + mu[tier]).powf(1.0) - 1.0 + sigma[tier] * 1.0_f64.sqrt() * shock;
                assert!((got[tier] - eelozano).abs() < 1e-12, "path {path} period {period} tier {tier}");
            }
        }
    }
    // A matrix of ones is the same thing as a uniform 1.0.
    let ones = Correlation::Matrix(vec![vec![1.0; 5]; 5]);
    assert_eq!(model(ReturnShape::Normal, &ones, 42), m);
}

#[test]
fn correlation_between_tiers_follows_the_matrix() {
    let independent = model(ReturnShape::Normal, &Correlation::Uniform(0.0), 1);
    let half = model(ReturnShape::Normal, &Correlation::Uniform(0.5), 1);
    let (a, b) = (draws(&independent, 0, SAMPLES), draws(&independent, 4, SAMPLES));
    assert!(correlation(&a, &b).abs() < 0.03);
    let (a, b) = (draws(&half, 0, SAMPLES), draws(&half, 4, SAMPLES));
    assert!((correlation(&a, &b) - 0.5).abs() < 0.03);
    // A full matrix: tiers 0 and 1 strongly tied, tier 2 against tier 0.
    let mut rows = vec![vec![0.0; 5]; 5];
    for (i, row) in rows.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    rows[0][1] = 0.9;
    rows[1][0] = 0.9;
    rows[0][2] = -0.3;
    rows[2][0] = -0.3;
    let tied = model(ReturnShape::Normal, &Correlation::Matrix(rows), 1);
    let (a, b, c) = (draws(&tied, 0, SAMPLES), draws(&tied, 1, SAMPLES), draws(&tied, 2, SAMPLES));
    assert!((correlation(&a, &b) - 0.9).abs() < 0.03);
    assert!((correlation(&a, &c) + 0.3).abs() < 0.03);
}

#[test]
fn a_correlation_that_cannot_hold_is_an_issue() {
    let identity = || {
        let mut rows = vec![vec![0.0; 5]; 5];
        for (i, row) in rows.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        rows
    };
    let mut contradiction = identity();
    for (i, j, v) in [(0, 1, 0.95), (1, 2, 0.95), (0, 2, -0.95)] {
        contradiction[i][j] = v;
        contradiction[j][i] = v;
    }
    let mut lopsided = identity();
    lopsided[0][1] = 0.4;
    let mut off_diagonal = identity();
    off_diagonal[3][3] = 0.5;
    let cases = [
        // Five tiers cannot all be correlated below -1/4 with each other.
        Correlation::Uniform(-0.5),
        Correlation::Uniform(1.5),
        Correlation::Uniform(f64::NAN),
        Correlation::Matrix(contradiction),
        Correlation::Matrix(lopsided),
        Correlation::Matrix(off_diagonal),
        Correlation::Matrix(vec![vec![1.0; 4]; 5]),
    ];
    for case in cases {
        match StochasticReturns::new(&means(), &spreads(), ReturnShape::LogNormal, &case, 0) {
            Err(issue) => assert_eq!(issue.code, "correlation_invalid", "{case:?}"),
            Ok(_) => panic!("{case:?} was accepted"),
        }
    }
}

#[test]
fn draws_depend_only_on_seed_path_and_period() {
    let c = Correlation::Uniform(0.3);
    let a = model(ReturnShape::LogNormal, &c, 9);
    let b = model(ReturnShape::LogNormal, &c, 9);
    // Asked in a different order, and after other calls, the answer is the same.
    let first = a.returns_for(3, 5);
    let _ = a.returns_for(0, 0);
    assert_eq!(first, b.returns_for(3, 5));
    assert_eq!(first, a.returns_for(3, 5));
    // Any of the three changing changes the draw.
    assert_ne!(first, a.returns_for(4, 5));
    assert_ne!(first, a.returns_for(3, 6));
    assert_ne!(first, model(ReturnShape::LogNormal, &c, 10).returns_for(3, 5));
    // A seed above 2^32 is a different seed from its low half.
    assert_ne!(
        model(ReturnShape::LogNormal, &c, 1 << 40).returns_for(3, 5),
        model(ReturnShape::LogNormal, &c, 0).returns_for(3, 5)
    );
}

#[test]
fn seeds_do_not_share_paths() {
    // Nearby seeds must not draw the same set of paths in another order.
    let c = Correlation::Uniform(0.3);
    let sorted = |seed: u64| {
        let m = model(ReturnShape::Normal, &c, seed);
        let mut v: Vec<u64> = (0..1_000).map(|p| m.returns_for(0, p).moderate.to_bits()).collect();
        v.sort_unstable();
        v
    };
    for (a, b) in [(0, 1), (0, 7), (5, 6), (1, 1025)] {
        let (a, b) = (sorted(a), sorted(b));
        let shared = a.iter().filter(|x| b.binary_search(x).is_ok()).count();
        assert_eq!(shared, 0, "seeds share {shared} draws");
    }
}

#[test]
fn draws_are_pinned_to_the_named_generator() {
    // Pins the library's output (ChaCha12 through `seed_from_u64`, and the standard normal), so a
    // dependency bump that changes saved seeds' results fails here. Each tier moves on the first
    // draw with correlation 1.0 and σ = 1 would be the shock itself; read it back from tier 0.
    let unit = rates([1.0; 5]);
    let m = StochasticReturns::new(&rates([0.0; 5]), &unit, ReturnShape::Normal, &Correlation::Uniform(1.0), 12345)
        .expect("valid");
    let shocks: Vec<f64> = (0..3).map(|p| m.returns_for(p, 2).very_aggressive).collect();
    let expected = PINNED;
    for (got, want) in shocks.iter().zip(expected) {
        assert!((got - want).abs() < 1e-12, "{shocks:?}");
    }
}

#[test]
fn log_normal_correlation_is_between_log_returns() {
    // Correlation applies to ln(1+r): with very different spreads the correlation of the returns
    // themselves comes out below the input.
    let wide = rates([0.9, 0.9, 0.2, 0.2, 0.05]);
    let m =
        StochasticReturns::new(&means(), &wide, ReturnShape::LogNormal, &Correlation::Uniform(0.5), 1).expect("valid");
    let (a, b) = (draws(&m, 0, SAMPLES), draws(&m, 1, SAMPLES));
    assert!(correlation(&a, &b) < 0.5);
    let logs = |xs: &[f64]| xs.iter().map(|r| r.ln_1p()).collect::<Vec<_>>();
    assert!((correlation(&logs(&a), &logs(&b)) - 0.5).abs() < 0.03);
}

#[test]
fn real_stress_reads_inflation_from_a_base_path_that_starts_before_the_plan() {
    let mut sequence = stress(ym(2030, 1), 1, StressReturns::AllTiers(0.0), ReturnBasis::Real);
    sequence.sequence.inflation = Some(0.09);
    let base = PriceLevel::Path(PricePath { start: ym(2028, 1), assumed: 0.02, rates: vec![0.10, 0.20, 0.30, 0.40] });
    let laid = stress_price_level(&base, ym(2030, 1), JANUARY, std::slice::from_ref(&sequence));
    let scripted = ScriptedReturns::new(FixedReturns::new(means()), ym(2030, 1), JANUARY, vec![sequence], laid);
    // Period 0 is 2030, which is index 2 of the path: the scripted 9%, not the 10% of 2028.
    assert!((scripted.returns_for(0, 0).moderate - 0.09).abs() < 1e-12);
    assert_eq!(scripted.returns_for(1, 0), means());
}

#[test]
fn fixed_returns_ignore_period_and_path() {
    let fixed = FixedReturns::new(means());
    assert_eq!(fixed.returns_for(0, 0), means());
    assert_eq!(fixed.returns_for(40, 999), means());
}

#[test]
fn scripted_periods_are_replaced_and_the_rest_are_unchanged() {
    let inner = model(ReturnShape::LogNormal, &Correlation::Uniform(0.5), 5);
    let reference = model(ReturnShape::LogNormal, &Correlation::Uniform(0.5), 5);
    // Three years from March 2030 on a January grid starting January 2028: periods 2, 3 and 4.
    let sequence = stress(ym(2030, 3), 3, StressReturns::AllTiers(-0.15), ReturnBasis::Nominal);
    let scripted = ScriptedReturns::new(inner, ym(2028, 1), JANUARY, vec![sequence], PriceLevel::Constant(0.02));
    for path in [0, 1, 17] {
        for period in 0..10 {
            let got = scripted.returns_for(period, path);
            if (2..5).contains(&period) {
                assert_eq!(got, rates([-0.15; 5]), "period {period}");
            } else {
                assert_eq!(got, reference.returns_for(period, path), "period {period}");
            }
        }
    }
}

#[test]
fn scripted_per_tier_real_returns_become_nominal_with_the_periods_inflation() {
    let written = [-0.2, -0.1, 0.0, 0.01, 0.02];
    let sequence = stress(ym(2029, 6), 2, StressReturns::PerTier(rates(written)), ReturnBasis::Real);
    // April grid, plan from June 2029: period 0 is the stub, period 1 starts April 2030.
    let prices = PriceLevel::Path(PricePath { start: ym(2029, 6), assumed: 0.02, rates: vec![0.10, 0.04] });
    let scripted = ScriptedReturns::new(FixedReturns::new(means()), ym(2029, 6), APRIL, vec![sequence], prices);
    let r0 = array(&scripted.returns_for(0, 0));
    let r1 = array(&scripted.returns_for(1, 0));
    assert!((r0[0] - (0.8 * 1.10 - 1.0)).abs() < 1e-12);
    assert!((r1[4] - (1.02 * 1.04 - 1.0)).abs() < 1e-12);
    assert_eq!(scripted.returns_for(2, 0), means());
    // Real returns are lower than the same figures nominal, so nominal is higher where prices rise.
    assert!(r0.iter().zip(written).all(|(got, written)| *got > written));
}

#[test]
fn switched_off_and_overlapping_sequences() {
    let mut off = stress(ym(2030, 1), 5, StressReturns::AllTiers(-0.5), ReturnBasis::Nominal);
    off.sequence.enabled = false;
    let early = stress(ym(2030, 1), 4, StressReturns::AllTiers(0.01), ReturnBasis::Nominal);
    let late = stress(ym(2031, 1), 1, StressReturns::AllTiers(0.02), ReturnBasis::Nominal);
    let scripted = ScriptedReturns::new(
        FixedReturns::new(means()),
        ym(2030, 1),
        JANUARY,
        vec![off, early, late],
        PriceLevel::Constant(0.0),
    );
    assert_eq!(scripted.returns_for(0, 0), rates([0.01; 5]));
    assert_eq!(scripted.returns_for(1, 0), rates([0.02; 5]), "the later sequence wins");
    assert_eq!(scripted.returns_for(3, 0), rates([0.01; 5]));
    assert_eq!(scripted.returns_for(4, 0), means());
    // A sequence that starts before the plan covers only the periods the plan has.
    let before = stress(ym(2028, 1), 4, StressReturns::AllTiers(0.5), ReturnBasis::Nominal);
    let scripted =
        ScriptedReturns::new(FixedReturns::new(means()), ym(2030, 1), JANUARY, vec![before], PriceLevel::Constant(0.0));
    assert_eq!(scripted.returns_for(1, 0), rates([0.5; 5]));
    assert_eq!(scripted.returns_for(2, 0), means());
}

#[test]
fn stress_inflation_replaces_the_price_level_only_for_its_years() {
    let mut high = stress(ym(2032, 1), 5, StressReturns::AllTiers(0.0), ReturnBasis::Nominal);
    high.sequence.inflation = Some(0.06);
    let without = stress(ym(2030, 1), 2, StressReturns::AllTiers(0.0), ReturnBasis::Nominal);
    let base = PriceLevel::Constant(0.02);
    let laid = stress_price_level(&base, ym(2030, 1), JANUARY, &[without.clone(), high.clone()]);
    let PriceLevel::Path(path) = &laid else {
        panic!("a scripted inflation gives a path");
    };
    assert_eq!(path.start, ym(2030, 1));
    assert_eq!(path.assumed, 0.02);
    assert_eq!(path.rates, vec![0.02, 0.02, 0.06, 0.06, 0.06, 0.06, 0.06]);
    // Prices rise faster over the scripted years and as the scenario says elsewhere.
    let curve = PriceCurve::new(&laid, JANUARY);
    let plain = PriceCurve::new(&base, JANUARY);
    assert!((curve.growth(0.0, 2.0) - plain.growth(0.0, 2.0)).abs() < 1e-12);
    assert!((curve.growth(2.0, 5.0) - 1.06_f64.powi(5)).abs() < 1e-12);
    assert!((curve.growth(7.0, 3.0) - plain.growth(7.0, 3.0)).abs() < 1e-12);
    // No sequence scripts inflation, or it is switched off: the base comes back as it was.
    assert_eq!(stress_price_level(&base, ym(2030, 1), JANUARY, &[without]), base);
    high.sequence.enabled = false;
    assert_eq!(stress_price_level(&base, ym(2030, 1), JANUARY, std::slice::from_ref(&high)), base);
    // A base path keeps its own rates outside the scripted years.
    high.sequence.enabled = true;
    let base_path = PriceLevel::Path(PricePath { start: ym(2030, 1), assumed: 0.03, rates: vec![0.01; 8] });
    let PriceLevel::Path(laid) = stress_price_level(&base_path, ym(2030, 1), JANUARY, &[high]) else {
        panic!("a path stays a path");
    };
    assert_eq!(laid.assumed, 0.03);
    assert_eq!(laid.rates, vec![0.01, 0.01, 0.06, 0.06, 0.06, 0.06, 0.06, 0.01]);
}

#[test]
fn a_huge_stress_length_is_bounded() {
    let mut forever = stress(ym(2030, 1), u32::MAX, StressReturns::AllTiers(0.0), ReturnBasis::Nominal);
    forever.sequence.inflation = Some(0.05);
    let PriceLevel::Path(path) = stress_price_level(&PriceLevel::Constant(0.02), ym(2030, 1), JANUARY, &[forever])
    else {
        panic!("a path");
    };
    assert!(path.rates.len() < 1_000);
}
