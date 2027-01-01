//! Discount-factor knots shared by the curve benches.

/// `count` half-year knots, starting at time zero, on a flat continuously compounded `rate`.
pub(crate) fn flat_discount_knots(rate: f64, count: usize) -> Vec<(f64, f64)> {
    (0..count)
        .map(|i| {
            let time = 0.5 * i as f64;
            (time, (-rate * time).exp())
        })
        .collect()
}
