//! Timing helper shared by the valuation benches.

use criterion::Bencher;
use std::hint::black_box;

/// Run `operation` once untimed, check the shape of its output, then time it.
///
/// Call this inside the closure of the case, so that a case that is not selected
/// does not run.
///
/// # Arguments
/// - `bencher`: Criterion's runner for the case. Only its `iter` loop is timed.
/// - `operation`: The operation to time. It must panic when it fails, for example
///   with `expect`.
/// - `validate`: Shape check on the untimed output, such as the number of rows. It
///   stops a failed setup from being timed as work. It does not check values.
pub fn bench<T>(
    bencher: &mut Bencher<'_>,
    mut operation: impl FnMut() -> T,
    validate: impl FnOnce(&T),
) {
    let output = operation();
    validate(&output);
    drop(output);
    bencher.iter(|| black_box(operation()));
}
