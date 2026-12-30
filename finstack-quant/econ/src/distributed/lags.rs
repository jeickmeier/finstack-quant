//! Shared panel and single-series unrestricted error-correction row.
//!
//! The row order is shared by the panel and time-series estimators. A driver
//! with zero lag order uses the current level. All other drivers use a lagged
//! level and changes starting at the current date.

/// Append y level, driver levels, lagged Δy and lag-major Δx columns.
/// Callers check the complete history and the dimensions before iteration.
pub(crate) fn ecm_row<'a>(
    row: &mut Vec<f64>,
    p: usize,
    q: &[usize],
    y: impl Fn(usize) -> f64,
    x: impl Fn(usize) -> &'a [f64],
) {
    row.push(y(1));
    for (j, &order) in q.iter().enumerate() {
        row.push(x(usize::from(order > 0))[j]);
    }
    for lag in 1..p {
        row.push(y(lag) - y(lag + 1));
    }
    for lag in 0..q.iter().copied().max().unwrap_or(0) {
        for (j, &order) in q.iter().enumerate() {
            if lag < order {
                row.push(x(lag)[j] - x(lag + 1)[j]);
            }
        }
    }
}
