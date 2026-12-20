use super::*;

#[test]
fn exact_radius_must_cover_both_endpoints() {
    assert!(contains(1.0, 0.125, "7/8", "9/8"));
    assert!(!contains(1.0, 0.125, "6/8", "1"));
    assert!(!contains(1.0, 0.125, "1", "10/8"));
    // Both rational endpoints round to 1.0. Binary64 endpoint
    // comparisons would accept the second, undersized radius.
    let lower = "18014398509481983/18014398509481984";
    let upper = "18014398509481985/18014398509481984";
    assert!(contains(
        1.0,
        f64::from_bits(0x3c90_0000_0000_0000),
        lower,
        upper
    ));
    assert!(!contains(
        1.0,
        f64::from_bits(0x3c80_0000_0000_0000),
        lower,
        upper
    ));
}

#[test]
fn invalid_certificates_fail_closed() {
    assert!(!contains(f64::NAN, 0.0, "1", "1"));
    assert!(!contains(1.0, f64::INFINITY, "1", "1"));
    assert!(!contains(1.0, -1.0, "1", "1"));
    assert!(!contains(1.0, 1.0, "2", "1"));
    assert!(!contains(1.0, 1.0, "1/0", "1"));
    assert!(!contains(1.0, 1.0, "1", "NaN"));
    assert!(!contains_eps(1.0, -1.0, true, "1", "1"));
}

#[test]
fn epsilon_radius_uses_exact_absolute_or_relative_scale() {
    let lower = "-4503599627370497/2251799813685248";
    assert!(contains_eps(-2.0, 1.0, true, lower, "-2"));
    assert!(!contains_eps(-2.0, 1.0, false, lower, "-2"));
    assert!(contains_eps(-2.0, 2.0, false, lower, "-2"));
    assert!(!contains_eps(0.0, 1.0, true, "0", "1/4503599627370496"));
}

#[test]
fn approx_eq_accepts_within_tolerance() {
    approx_eq(1.005, 1.0, 0.01, "value");
}

#[test]
#[should_panic(expected = "value")]
fn approx_eq_rejects_outside_tolerance() {
    approx_eq(1.02, 1.0, 0.01, "value");
}

#[test]
fn relative_eq_accepts_within_tolerance() {
    relative_eq(100.5, 100.0, 0.01, "yield");
}

#[test]
#[should_panic(expected = "yield")]
fn relative_eq_rejects_outside_tolerance() {
    relative_eq(102.0, 100.0, 0.01, "yield");
}

#[test]
fn in_range_accepts_within_bounds() {
    in_range(0.5, 0.0, 1.0, "probability");
}

#[test]
#[should_panic(expected = "probability")]
fn in_range_rejects_outside_bounds() {
    in_range(1.5, 0.0, 1.0, "probability");
}

#[test]
#[should_panic(expected = "probability")]
fn in_range_rejects_infinite_bounds() {
    in_range(0.5, f64::NEG_INFINITY, f64::INFINITY, "probability");
}

#[test]
#[should_panic(expected = "probability")]
fn in_range_rejects_non_finite_actual() {
    in_range(f64::NAN, 0.0, 1.0, "probability");
}

#[test]
#[should_panic(expected = "probability")]
fn in_range_rejects_inverted_bounds() {
    in_range(0.5, 1.0, 0.0, "probability");
}

#[test]
#[should_panic(expected = "zero_ref")]
fn relative_eq_rejects_zero_expected() {
    relative_eq(0.0, 0.0, 0.01, "zero_ref");
}

#[test]
#[should_panic(expected = "nan_actual")]
fn approx_eq_rejects_non_finite_input() {
    approx_eq(f64::NAN, 1.0, 0.01, "nan_actual");
}

#[test]
#[should_panic(expected = "neg_tol")]
fn approx_eq_rejects_negative_tolerance() {
    approx_eq(1.0, 1.0, -0.01, "neg_tol");
}
