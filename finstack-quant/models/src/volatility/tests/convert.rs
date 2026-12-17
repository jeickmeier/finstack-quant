use super::VolatilityConvention;
use super::*;
use crate::closed_form::{bachelier_call, black_call};

fn atm_price(convention: VolatilityConvention, forward: f64, vol: f64, t: f64) -> f64 {
    match convention {
        VolatilityConvention::Normal => bachelier_call(forward, forward, vol, t),
        VolatilityConvention::Lognormal => black_call(forward, forward, vol, t),
        VolatilityConvention::ShiftedLognormal { shift } => {
            black_call(forward + shift, forward + shift, vol, t)
        }
    }
}

fn assert_price_matched(
    from_conv: VolatilityConvention,
    to_conv: VolatilityConvention,
    forward: f64,
    t: f64,
    from_vol: f64,
    to_vol: f64,
) {
    let p_from = atm_price(from_conv, forward, from_vol, t);
    let p_to = atm_price(to_conv, forward, to_vol, t);
    let err = (p_to - p_from).abs();
    assert!(
        err <= 1e-12,
        "ATM price mismatch: from={p_from}, to={p_to}, err={err}, forward={forward}, t={t}, from_vol={from_vol}, to_vol={to_vol}"
    );
}

#[test]
fn test_normal_vs_lognormal_atm_conversion() {
    let round_trip = |forward, normal_vol| {
        let lognormal_vol = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");
        assert_price_matched(
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            normal_vol,
            lognormal_vol,
        );

        let recovered_normal = convert_atm_volatility(
            lognormal_vol,
            VolatilityConvention::Lognormal,
            VolatilityConvention::Normal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");
        assert!(
            (recovered_normal - normal_vol).abs() < 1e-10,
            "Round-trip at forward {forward} gave {recovered_normal}, expected {normal_vol}"
        );
        lognormal_vol
    };

    let lognormal = round_trip(0.05, 0.01);
    assert!(
        lognormal > 0.15 && lognormal < 0.25,
        "lognormal vol {lognormal} out of range"
    );
    round_trip(0.045, 0.012);
}

#[test]
fn test_round_trip_normal_to_shifted_lognormal() {
    let forward = 0.03;
    let normal_vol = 0.008;
    let shift = 0.02;

    let shifted_ln = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::ShiftedLognormal { shift },
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("conversion should succeed");

    assert_price_matched(
        VolatilityConvention::Normal,
        VolatilityConvention::ShiftedLognormal { shift },
        forward,
        1.0,
        normal_vol,
        shifted_ln,
    );

    let recovered = convert_atm_volatility(
        shifted_ln,
        VolatilityConvention::ShiftedLognormal { shift },
        VolatilityConvention::Normal,
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("conversion should succeed");

    assert!(
        (recovered - normal_vol).abs() < 1e-8,
        "Round trip failed: got {recovered}, expected {normal_vol}"
    );
}

#[test]
fn test_round_trip_lognormal_to_shifted_lognormal() {
    let forward = 0.04;
    let ln_vol = 0.25;
    let shift = 0.01;

    let shifted_ln = convert_atm_volatility(
        ln_vol,
        VolatilityConvention::Lognormal,
        VolatilityConvention::ShiftedLognormal { shift },
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("conversion should succeed");

    assert_price_matched(
        VolatilityConvention::Lognormal,
        VolatilityConvention::ShiftedLognormal { shift },
        forward,
        1.0,
        ln_vol,
        shifted_ln,
    );

    let recovered = convert_atm_volatility(
        shifted_ln,
        VolatilityConvention::ShiftedLognormal { shift },
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("conversion should succeed");

    assert!(
        (recovered - ln_vol).abs() < 1e-8,
        "Round trip failed: got {recovered}, expected {ln_vol}"
    );
}

#[test]
fn test_negative_forward_lognormal_errors() {
    for forward in [-0.01, 0.0] {
        let err = convert_atm_volatility(
            0.01,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect_err("expected error for nonpositive forward");
        assert!(
            err.to_string()
                .contains("Lognormal volatility requires positive forward"),
            "Expected a positive-forward error for {forward}, got {err}"
        );
    }
}

#[test]
fn test_negative_forward_with_shifted_lognormal() {
    let forward = -0.01; // -1% forward rate
    let normal_vol = 0.01;
    let shift = 0.02; // Shift makes (F + shift) = 1% > 0

    // This should succeed because shifted forward is positive
    let shifted_ln = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::ShiftedLognormal { shift },
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("conversion should succeed with sufficient shift");

    assert!(shifted_ln > 0.0);
}

#[test]
fn test_insufficient_shift_errors() {
    let forward = -0.03; // -3% forward rate
    let normal_vol = 0.01;
    let shift = 0.02; // Insufficient: (F + shift) = -1% < 0

    let result = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::ShiftedLognormal { shift },
        forward,
        1.0,
        1e-12,
        1e-9,
    );

    let err = result.expect_err("expected error for insufficient shift");
    assert!(
        err.to_string().contains("Shifted forward must be positive"),
        "Expected NonPositiveShiftedForward error, got: {err}"
    );
}

#[test]
fn test_invalid_volatility_errors() {
    let forward = 0.05;

    // Zero volatility
    let result = convert_atm_volatility(
        0.0,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        1e-12,
        1e-9,
    );
    assert_eq!(result.unwrap(), 0.0);

    // Negative volatility
    let result = convert_atm_volatility(
        -0.1,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        1e-12,
        1e-9,
    );
    assert!(result.is_err());

    // NaN volatility
    let result = convert_atm_volatility(
        f64::NAN,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        1e-12,
        1e-9,
    );
    assert!(result.is_err());

    // Infinite volatility
    let result = convert_atm_volatility(
        f64::INFINITY,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        1e-12,
        1e-9,
    );
    assert!(result.is_err());
}

#[test]
fn test_invalid_time_to_expiry_errors() {
    let result = convert_atm_volatility(
        0.01,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        0.05,
        -1.0,
        1e-12,
        1e-9,
    );

    let err = result.expect_err("expected error for negative time to expiry");
    assert!(
        err.to_string().contains("Invalid time to expiry"),
        "Expected InvalidTimeToExpiry error, got: {err}"
    );
}

#[test]
fn test_same_convention_returns_unchanged() {
    let vol = 0.15;
    let forward = 0.05;

    // Normal -> Normal
    let result = convert_atm_volatility(
        vol,
        VolatilityConvention::Normal,
        VolatilityConvention::Normal,
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("should succeed");
    assert_eq!(result, vol);

    // Lognormal -> Lognormal
    let result = convert_atm_volatility(
        vol,
        VolatilityConvention::Lognormal,
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("should succeed");
    assert_eq!(result, vol);

    // ShiftedLognormal -> ShiftedLognormal (same shift)
    let result = convert_atm_volatility(
        vol,
        VolatilityConvention::ShiftedLognormal { shift: 0.02 },
        VolatilityConvention::ShiftedLognormal { shift: 0.02 },
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("should succeed");
    assert_eq!(result, vol);
}

#[test]
fn test_different_shifts_conversion() {
    let forward = 0.03;
    let vol = 0.20;
    let shift1 = 0.01;
    let shift2 = 0.03;

    let converted = convert_atm_volatility(
        vol,
        VolatilityConvention::ShiftedLognormal { shift: shift1 },
        VolatilityConvention::ShiftedLognormal { shift: shift2 },
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("conversion should succeed");

    assert_price_matched(
        VolatilityConvention::ShiftedLognormal { shift: shift1 },
        VolatilityConvention::ShiftedLognormal { shift: shift2 },
        forward,
        1.0,
        vol,
        converted,
    );

    // Round trip
    let recovered = convert_atm_volatility(
        converted,
        VolatilityConvention::ShiftedLognormal { shift: shift2 },
        VolatilityConvention::ShiftedLognormal { shift: shift1 },
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("conversion should succeed");

    assert!(
        (recovered - vol).abs() < 1e-8,
        "Round trip failed: got {recovered}, expected {vol}"
    );
}

#[test]
fn test_zero_time_to_expiry() {
    assert!(
        convert_atm_volatility(
            0.15,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            0.05,
            0.0,
            1e-12,
            1e-9,
        )
        .is_err()
    );
}

#[test]
fn test_representative_atm_cases() {
    // Test cases representing typical market scenarios

    // Case 1: Low rate environment
    let normal_vol = 0.005; // 50bp normal vol
    let forward = 0.01; // 1% forward
    let t = 1.0;

    let result = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        t,
        1e-12,
        1e-9,
    )
    .expect("should succeed");

    assert_price_matched(
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        t,
        normal_vol,
        result,
    );

    // Case 2: Higher rate environment
    let normal_vol = 0.012; // 120bp normal vol
    let forward = 0.04; // 4% forward
    let t = 1.0;
    let result = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        t,
        1e-12,
        1e-9,
    )
    .expect("should succeed");
    assert_price_matched(
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        t,
        normal_vol,
        result,
    );

    // Case 3: Longer expiry
    let normal_vol = 0.008;
    let forward = 0.03;

    let ln_1y = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("should succeed");

    let ln_5y = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        5.0,
        1e-12,
        1e-9,
    )
    .expect("should succeed");

    // Both should price-match for their respective expiries.
    assert_price_matched(
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        1.0,
        normal_vol,
        ln_1y,
    );
    assert_price_matched(
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        forward,
        5.0,
        normal_vol,
        ln_5y,
    );
}
