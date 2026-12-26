//! Custom assertion helpers for risk tests.
//!
//! These helpers provide better error messages and consistent tolerance handling.

/// Assert that a value is positive.
///
/// # Arguments
///
/// * `value` - Quantity under test; the assertion fails unless it is strictly greater than zero.
/// * `name` - Label for the value in the assertion message.
#[track_caller]
pub fn assert_positive(value: f64, name: &str) {
    assert!(
        value > 0.0,
        "assertion failed: {name} should be positive, got {value}"
    );
}

/// Assert that a value is non-negative.
///
/// # Arguments
///
/// * `value` - Quantity under test; the assertion fails if it is below zero.
/// * `name` - Label for the value in the assertion message.
#[track_caller]
pub fn assert_non_negative(value: f64, name: &str) {
    assert!(
        value >= 0.0,
        "assertion failed: {name} should be non-negative, got {value}"
    );
}

/// Assert that a value is finite (not NaN or infinity).
///
/// # Arguments
///
/// * `value` - Quantity under test; the assertion fails on NaN or an infinite value.
/// * `name` - Label for the value in the assertion message.
#[track_caller]
pub fn assert_finite(value: f64, name: &str) {
    assert!(
        value.is_finite(),
        "assertion failed: {name} should be finite, got {value}"
    );
}

/// Assert that two [`finstack_quant_core::money::Money`] values share a currency and agree within `tolerance` (`<=`).
///
/// # Arguments
///
/// * `actual` - Computed monetary value under test.
/// * `expected` - Independently prepared reference monetary value.
/// * `tolerance` - Maximum permitted absolute difference in currency units (inclusive).
/// * `name` - Label identifying the assertion in failure messages.
#[track_caller]
pub fn assert_money_approx_eq(
    actual: finstack_quant_core::money::Money,
    expected: finstack_quant_core::money::Money,
    tolerance: f64,
    name: &str,
) {
    assert_eq!(
        actual.currency(),
        expected.currency(),
        "assertion failed: {name} currency mismatch ({} vs {})",
        actual.currency(),
        expected.currency()
    );
    let diff = (actual.amount() - expected.amount()).abs();
    assert!(
        diff <= tolerance,
        "assertion failed: {name} expected {} {}, got {} {} (diff: {diff}, tolerance: {tolerance})",
        expected.amount(),
        expected.currency(),
        actual.amount(),
        actual.currency(),
    );
}
