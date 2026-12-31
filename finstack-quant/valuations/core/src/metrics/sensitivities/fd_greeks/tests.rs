#[test]
fn spot_bump_uses_represented_nodes_without_minimum_floor() {
    // Record 11 Cl. 2-3: no MIN_ABSOLUTE_BUMP floor and bump_fraction must be in (0, 1).
    let tiny_spot = 1e-12;
    let bump_fraction = 0.01;
    let bump = super::effective_spot_bump(tiny_spot, bump_fraction).expect("valid tiny spot bump");
    assert_eq!(bump.relative, 0.01);
    let expected_up = tiny_spot * (1.0 + bump_fraction) - tiny_spot;
    let expected_down = tiny_spot - tiny_spot * (1.0 - bump_fraction);
    assert_eq!(bump.up_width, expected_up);
    assert_eq!(bump.down_width, expected_down);

    // Out-of-domain relative bump fractions are rejected.
    assert!(super::effective_spot_bump(100.0, 0.0).is_err());
    assert!(super::effective_spot_bump(100.0, 1.0).is_err());
    assert!(super::effective_spot_bump(100.0, 1.5).is_err());
    assert!(super::effective_spot_bump(100.0, f64::NAN).is_err());

    // Unequal binary64 rounding around 2^52 records distinct actual widths.
    let s0 = (1_u64 << 52) as f64;
    let b = super::effective_spot_bump(s0, 0.625 / s0).expect("valid represented bump");
    assert_eq!(b.up_width, 1.0);
    assert_eq!(b.down_width, 0.5);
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
