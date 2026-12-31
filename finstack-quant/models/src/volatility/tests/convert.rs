use super::VolatilityConvention;
use super::*;
use crate::closed_form::{bachelier_unit_price, black_unit_price};
use crate::types::OptionType;

// Offline references use Python NormalDist.inv_cdf on the analytic ATM
// premium. The effective Black levels are explicit market inputs. A 1e-12
// absolute premium budget matches the conversion request, with 1e-10 in vol
// for the small rate levels in this grid.
#[test]
fn normal_and_black_quotes_match_independent_atm_references() {
    use VolatilityConvention::{Lognormal, Normal, ShiftedLognormal};
    for (forward, expiry, normal, target, level, expected, premium) in [
        (
            0.05,
            1.0,
            0.01,
            Lognormal,
            0.05,
            0.20033450506388506,
            0.003989422804014327,
        ),
        (
            0.045,
            1.0,
            0.012,
            Lognormal,
            0.045,
            0.2674617445257928,
            0.004787307364817192,
        ),
        (
            0.03,
            1.0,
            0.008,
            ShiftedLognormal { shift: 0.02 },
            0.05,
            0.16017105002014018,
            0.0031915382432114617,
        ),
        (
            -0.01,
            1.0,
            0.01,
            ShiftedLognormal { shift: 0.02 },
            0.01,
            1.0457601256503286,
            0.003989422804014327,
        ),
        (
            0.01,
            1.0,
            0.005,
            Lognormal,
            0.01,
            0.505325436469279,
            0.0019947114020071634,
        ),
        (
            0.04,
            1.0,
            0.012,
            Lognormal,
            0.04,
            0.3011339464190871,
            0.004787307364817192,
        ),
        (
            0.03,
            1.0,
            0.008,
            Lognormal,
            0.03,
            0.2674617445257928,
            0.0031915382432114617,
        ),
        (
            0.03,
            5.0,
            0.008,
            Lognormal,
            0.03,
            0.27074512133163403,
            0.007136496464611085,
        ),
    ] {
        let black =
            convert_atm_volatility(normal, Normal, target, forward, expiry, 1e-12, 1e-9).unwrap();
        let converted =
            convert_atm_volatility(expected, target, Normal, forward, expiry, 1e-12, 1e-9).unwrap();
        assert!((black - expected).abs() < 1e-10);
        assert!((converted - normal).abs() < 1e-10);
        assert!(
            (black_unit_price(level, level, black, expiry, OptionType::Call) - premium).abs()
                <= 1e-12
        );
        assert!(
            (bachelier_unit_price(forward, forward, converted, expiry, OptionType::Call) - premium)
                .abs()
                <= 1e-12
        );
    }
}

#[test]
fn black_displacements_match_independent_atm_references() {
    use VolatilityConvention::{Lognormal, ShiftedLognormal};
    for (forward, source, from_level, from_vol, target, to_level, expected, premium) in [
        (
            0.04,
            Lognormal,
            0.04,
            0.25,
            ShiftedLognormal { shift: 0.01 },
            0.05,
            0.19981228366773385,
            0.003979057986409031,
        ),
        (
            0.03,
            ShiftedLognormal { shift: 0.01 },
            0.04,
            0.2,
            ShiftedLognormal { shift: 0.03 },
            0.06,
            0.13320986986607838,
            0.003186226982162318,
        ),
    ] {
        let to =
            convert_atm_volatility(from_vol, source, target, forward, 1.0, 1e-12, 1e-9).unwrap();
        let from =
            convert_atm_volatility(expected, target, source, forward, 1.0, 1e-12, 1e-9).unwrap();
        assert!((to - expected).abs() < 1e-10);
        assert!((from - from_vol).abs() < 1e-10);
        assert!(
            (black_unit_price(from_level, from_level, from, 1.0, OptionType::Call) - premium).abs()
                <= 1e-12
        );
        assert!(
            (black_unit_price(to_level, to_level, to, 1.0, OptionType::Call) - premium).abs()
                <= 1e-12
        );
    }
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
fn atm_replay_requires_a_resolved_positive_component() {
    use VolatilityConvention::{Lognormal, Normal, ShiftedLognormal};
    // With F=T=1 and positive sigma, erf lies strictly below its linear
    // term. Equal rounded linear premiums cannot establish an exact match.
    assert!(convert_atm_volatility(1e-10, Normal, Lognormal, 1.0, 1.0, 0.0, 1e-9).is_err());
    // MODELS-ANALYTIC-22: D/A_t is about 2^-2074, below binary64.
    let target = ShiftedLognormal {
        shift: f64::from_bits(1),
    };
    assert!(
        convert_atm_volatility(
            150.0,
            Lognormal,
            target,
            2.0_f64.powi(1000),
            1.0,
            1e-12,
            1e-9
        )
        .is_err()
    );
}
