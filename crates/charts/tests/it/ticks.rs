//! Grid values cover what is drawn, on round steps, and stay few.

use retirecraft_charts::nice_ticks;

#[test]
fn the_ticks_cover_the_range_rise_evenly_and_stay_few() {
    for (low, high) in [(0.0, 1.0), (0.0, 465_188.0), (-1_234.5, 98_765.0), (0.0, 0.001), (5.0, 5.0), (-3e9, -1e9)] {
        let ticks = nice_ticks(low, high, 5);
        assert!(ticks.len() >= 2 && ticks.len() <= 20, "{low}..{high}: {ticks:?}");
        assert!(ticks[0] <= low && *ticks.last().unwrap() >= high.max(low), "{low}..{high}: {ticks:?}");
        let steps: Vec<f64> = ticks.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(steps.iter().all(|s| *s > 0.0 && (s - steps[0]).abs() <= steps[0] * 1e-9), "{ticks:?}");
    }
}

#[test]
fn values_that_are_not_numbers_give_no_ticks() {
    assert!(nice_ticks(f64::NAN, 1.0, 5).is_empty());
    assert!(nice_ticks(0.0, f64::INFINITY, 5).is_empty());
    assert!(nice_ticks(0.0, 1.0, 0).is_empty());
}
