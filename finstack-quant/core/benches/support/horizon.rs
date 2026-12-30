//! 30-year curve inputs and query times shared by the batch-query benches.

/// Knot counts of the batch-query cases: a quoted curve, a dense one and a stress case.
pub(crate) const KNOT_COUNTS: [usize; 3] = [10, 50, 250];

/// Length in years of the curves that batches query.
pub(crate) const HORIZON: f64 = 30.0;

/// `count` evenly spaced times from zero to [`HORIZON`].
pub(crate) fn horizon_times(count: usize) -> impl Iterator<Item = f64> {
    (0..count).map(move |i| HORIZON * i as f64 / (count - 1) as f64)
}

/// `count` discount factors to [`HORIZON`] on a zero curve rising from 3% to 4.5%.
pub(crate) fn rising_discount_knots(count: usize) -> Vec<(f64, f64)> {
    horizon_times(count)
        .map(|time| {
            let zero = 0.045 - 0.015 * (-time / 4.0).exp();
            (time, (-zero * time).exp())
        })
        .collect()
}

/// 100 query times spread evenly inside [`HORIZON`].
pub(crate) fn query_times() -> Vec<f64> {
    (0..100)
        .map(|i| HORIZON * (i as f64 + 0.5) / 100.0)
        .collect()
}
