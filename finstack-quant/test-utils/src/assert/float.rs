/// Whether `error` is within `tolerance`, rejecting any nonfinite input.
fn is_within(actual: f64, expected: f64, tolerance: f64, error: f64) -> bool {
    actual.is_finite() && expected.is_finite() && tolerance.is_finite() && error <= tolerance
}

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
    let error = (actual - expected).abs();
    assert!(
        is_within(actual, expected, tolerance, error),
        "{label}: actual={actual}, expected={expected}, tolerance={tolerance}, \
         error={error:.6e}"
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
    // Undefined at a zero reference, so no finite tolerance accepts it.
    let error = if expected == 0.0 {
        f64::INFINITY
    } else {
        ((actual - expected) / expected).abs()
    };
    assert!(
        is_within(actual, expected, tolerance, error),
        "{label}: actual={actual}, expected={expected}, relative tolerance={tolerance}, \
         error={error:.6e}"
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
