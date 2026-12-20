use crate::golden::Tolerance;

/// Panic unless `actual` is within an absolute `tolerance` of `expected`.
///
/// # Arguments
///
/// * `actual` - Observed value produced by the code under test.
/// * `expected` - Reference value `actual` is compared against.
/// * `tolerance` - Maximum allowed `|actual - expected|`, in the same units
///   as `actual` and `expected`.
/// * `label` - Short description of the compared quantity, included in the
///   panic message.
///
/// # Panics
///
/// Panics when `|actual - expected| > tolerance`.
#[track_caller]
pub fn approx_eq(actual: f64, expected: f64, tolerance: f64, label: &str) {
    let tol = Tolerance::Abs(tolerance);
    assert!(
        tol.is_within(actual, expected),
        "{label}: actual={actual}, expected={expected}, tolerance={tolerance}, \
         error={:.6e}",
        tol.compute_error(actual, expected)
    );
}

/// Panic unless `actual` is within a relative `tolerance` (as a fraction) of
/// `expected`.
///
/// # Arguments
///
/// * `actual` - Observed value produced by the code under test.
/// * `expected` - Finite, nonzero reference. Use [`approx_eq`] for a zero target.
/// * `tolerance` - Maximum allowed `|actual - expected| / |expected|`,
///   expressed as a fraction (e.g. `0.01` for 1%).
/// * `label` - Short description of the compared quantity, included in the
///   panic message.
///
/// # Panics
///
/// Panics for a zero reference, nonfinite inputs or relative error above `tolerance`.
#[track_caller]
pub fn relative_eq(actual: f64, expected: f64, tolerance: f64, label: &str) {
    let tol = Tolerance::Rel(tolerance);
    assert!(
        tol.is_within(actual, expected),
        "{label}: actual={actual}, expected={expected}, relative tolerance={tolerance}, \
         error={:.6e}",
        tol.compute_error(actual, expected)
    );
}

/// Panic unless `min <= actual <= max`.
///
/// # Arguments
///
/// * `actual` - Observed value produced by the code under test.
/// * `min` - Inclusive lower bound.
/// * `max` - Inclusive upper bound.
/// * `label` - Short description of the compared quantity, included in the
///   panic message.
///
/// # Panics
///
/// Panics when `actual`, `min`, or `max` is non-finite, `min > max`, or
/// `actual` falls outside `[min, max]`.
#[track_caller]
pub fn in_range(actual: f64, min: f64, max: f64, label: &str) {
    assert!(
        actual.is_finite()
            && min.is_finite()
            && max.is_finite()
            && min <= max
            && actual >= min
            && actual <= max,
        "{label}: actual={actual} outside range [{min}, {max}]"
    );
}
