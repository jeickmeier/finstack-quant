#[test]
fn spot_bump_applies_minimum_floor_to_applied_relative_bump() {
    // Very small spot should apply a relative bump that matches the floored denominator.
    let tiny_spot = 1e-12;
    let bump_fraction = 0.01;
    let bump = super::effective_spot_bump(tiny_spot, bump_fraction);

    // The market bump and finite-difference denominator should agree.
    assert_eq!(bump.absolute, 1e-8);
    assert_eq!(bump.relative, 10_000.0);
}

#[test]
fn validate_spot_rejects_nan() {
    let result = super::validate_spot(f64::NAN, "test");
    assert!(result.is_err(), "NaN spot should be rejected");
}

#[test]
fn validate_spot_rejects_infinity() {
    let result = super::validate_spot(f64::INFINITY, "test");
    assert!(result.is_err(), "infinite spot should be rejected");
}

#[test]
fn validate_spot_accepts_positive_finite() {
    let result = super::validate_spot(100.0, "test");
    assert!(result.is_ok(), "positive finite spot should be accepted");
}
