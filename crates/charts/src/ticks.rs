//! Grid values on round numbers: 1, 2 or 5 times a power of ten.

/// At most about `count` rising values on round numbers that cover `low` to `high`: the first at or below `low`, the
/// last at or above `high`. Empty when either end is not a number or `count` is zero.
pub fn nice_ticks(low: f64, high: f64, count: usize) -> Vec<f64> {
    if !low.is_finite() || !high.is_finite() || count == 0 {
        return Vec::new();
    }
    let (low, high) = if high > low { (low, high) } else { (low, low + 1.0) };
    let raw = (high - low) / count as f64;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * magnitude).find(|s| *s >= raw).unwrap_or(10.0 * magnitude);
    if !step.is_finite() || step <= 0.0 {
        return Vec::new();
    }
    let first = (low / step).floor() as i64;
    let last = (high / step).ceil() as i64;
    // `count` is a few, so the range is small; the cap keeps a bad step from making a huge list.
    (first..=last).take(count.saturating_mul(4).max(2)).map(|k| k as f64 * step).collect()
}
