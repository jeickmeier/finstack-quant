//! SABR cube references from QuantLib 1.43, with the exact Hagan B.70a
//! normal beta-zero limit tabulated via asinh. Tolerances cover floating point
//! differences in equivalent expansions and interpolation.
//!
use finstack_quant_core::market_data::surfaces::SabrParameterData;
use finstack_quant_core::market_data::surfaces::{VolCube, VolInterpolationMode, VolQuoteType};
use finstack_quant_models::volatility::{VolBoundary, VolPoint};

#[test]
fn test_vol_cube_from_grid_axes() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid(
        "USD-SWAPTION",
        &[1.0, 5.0],
        &[2.0, 10.0],
        &[p; 4],
        &[0.03, 0.035, 0.04, 0.045],
    )
    .unwrap();

    assert_eq!(cube.id().as_str(), "USD-SWAPTION");
    assert_eq!(cube.expiries(), &[1.0, 5.0]);
    assert_eq!(cube.tenors(), &[2.0, 10.0]);
    assert_eq!(cube.grid_shape(), (2, 2));
}

#[test]
fn test_vol_cube_from_grid() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let params = vec![p; 4];
    let forwards = vec![0.03, 0.035, 0.04, 0.045];
    let cube = VolCube::from_grid("TEST", &[1.0, 5.0], &[2.0, 10.0], &params, &forwards).unwrap();
    assert_eq!(cube.grid_shape(), (2, 2));
}

#[test]
fn test_vol_cube_validation_rejects_bad_input() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    // Wrong number of params
    let result = VolCube::from_grid("BAD", &[1.0, 5.0], &[2.0, 10.0], &[p; 3], &[0.03; 3]);
    assert!(result.is_err());
    // Unsorted expiries
    let result = VolCube::from_grid("BAD", &[5.0, 1.0], &[2.0, 10.0], &[p; 4], &[0.03; 4]);
    assert!(result.is_err());
}

#[test]
fn test_vol_cube_serde_roundtrips_interpolation_mode_and_grid_state() {
    let p0 = SabrParameterData::new(0.030, 0.5, 0.4, -0.2, None).unwrap();
    let p1 = SabrParameterData::new(0.040, 0.5, 0.5, -0.1, None).unwrap();
    let cube = VolCube::from_grid(
        "USD-SWAPTION",
        &[1.0, 5.0],
        &[2.0, 10.0],
        &[p0, p1, p0, p1],
        &[0.030, 0.035, 0.040, 0.045],
    )
    .unwrap()
    .with_interpolation_mode(VolInterpolationMode::TotalVariance);

    let json = serde_json::to_string(&cube).unwrap();
    assert!(
        json.contains("\"interpolation_mode\":\"total_variance\""),
        "serialized cube should preserve the interpolation mode: {json}"
    );

    let roundtrip: VolCube = serde_json::from_str(&json).unwrap();
    assert_eq!(
        roundtrip.interpolation_mode(),
        VolInterpolationMode::TotalVariance
    );
    assert_eq!(roundtrip.id(), cube.id());
    assert_eq!(roundtrip.expiries(), cube.expiries());
    assert_eq!(roundtrip.tenors(), cube.tenors());
    assert_eq!(roundtrip.grid_shape(), cube.grid_shape());
    assert_eq!(
        roundtrip.params_at(0, 1).unwrap(),
        cube.params_at(0, 1).unwrap()
    );
    assert_eq!(
        roundtrip.forward_at(1, 0).unwrap(),
        cube.forward_at(1, 0).unwrap()
    );
    let (n_exp, n_ten) = cube.grid_shape();
    for (e, t) in [(n_exp, 0), (0, n_ten)] {
        let err = cube.params_at(e, t).unwrap_err().to_string();
        assert!(err.contains("outside shape"), "{err}");
        assert!(cube.forward_at(e, t).is_err());
    }

    let serialized = serde_json::to_value(roundtrip).unwrap();
    assert_eq!(serialized["interpolation_mode"], "total_variance");
}

#[test]
fn total_variance_mode_changes_off_expiry_interpolation() {
    let p0 = SabrParameterData::new(0.02, 0.5, 0.3, -0.2, None).unwrap();
    let p1 = SabrParameterData::new(0.10, 0.5, 0.3, -0.2, None).unwrap();
    let base = VolCube::from_grid("MODE", &[1.0, 5.0], &[5.0], &[p0, p1], &[0.03, 0.03]).unwrap();
    let total_variance = base
        .clone()
        .with_interpolation_mode(VolInterpolationMode::TotalVariance);

    let direct = finstack_quant_models::volatility::get_cube_vol(
        &base,
        3.0,
        5.0,
        0.03,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let interpolated = finstack_quant_models::volatility::get_cube_vol(
        &total_variance,
        3.0,
        5.0,
        0.03,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    assert!(
        (direct - interpolated).abs() > 1e-6,
        "interpolation modes must not be behaviorally identical"
    );

    let v1 = finstack_quant_models::volatility::get_cube_vol(
        &total_variance,
        1.0,
        5.0,
        0.03,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let v5 = finstack_quant_models::volatility::get_cube_vol(
        &total_variance,
        5.0,
        5.0,
        0.03,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    assert!((v1 - 0.11620015522496001).abs() < 1e-12);
    assert!((v5 - 0.5952253083519912).abs() < 1e-12);
    assert!((direct - 0.3523357745354685).abs() < 1e-12);
    let expected = 0.5454307647153638;
    assert!((interpolated - expected).abs() < 1e-12);
}

#[test]
fn total_variance_materialized_slice_matches_canonical_cube_query() {
    let p0 = SabrParameterData::new(0.02, 0.5, 0.3, -0.2, None).unwrap();
    let p1 = SabrParameterData::new(0.10, 0.5, 0.3, -0.2, None).unwrap();
    let cube = VolCube::from_grid("MODE", &[1.0, 5.0], &[2.0], &[p0, p1], &[0.03, 0.03])
        .unwrap()
        .with_interpolation_mode(VolInterpolationMode::TotalVariance);
    let strike = 0.03;

    let surface = finstack_quant_models::volatility::materialize_cube_expiry_slice(
        &cube,
        3.0,
        &[strike],
        VolQuoteType::BlackLognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-EXPIRY",
    )
    .unwrap();
    let canonical = finstack_quant_models::volatility::get_cube_vol_clamped(
        &cube,
        3.0,
        2.0,
        strike,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let actual =
        finstack_quant_models::volatility::get_cube_expiry_slice_vol(&surface, 2.0, strike)
            .unwrap();
    assert!((actual - 0.5454307647153638).abs() < 1e-12);
    assert!((canonical - 0.5454307647153638).abs() < 1e-12);
    assert!((actual - canonical).abs() < 1e-12);

    assert!(
        finstack_quant_models::volatility::materialize_cube_expiry_slice(
            &cube,
            f64::NAN,
            &[strike],
            VolQuoteType::BlackLognormal,
            finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            "SABR-EXPIRY"
        )
        .is_err()
    );
    assert!(
        finstack_quant_models::volatility::materialize_cube_tenor_slice(
            &cube,
            f64::NAN,
            &[strike],
            VolQuoteType::BlackLognormal,
            finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            "SABR-TENOR"
        )
        .is_err()
    );
    assert!(
        finstack_quant_models::volatility::materialize_cube_expiry_slice(
            &cube,
            3.0,
            &[f64::NAN],
            VolQuoteType::BlackLognormal,
            finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            "SABR-EXPIRY"
        )
        .is_err()
    );
}

#[test]
fn vol_cube_and_sabr_parameter_data_reject_invalid_inputs() {
    assert!(SabrParameterData::new(0.03, 0.5, 0.4, -0.2, Some(f64::NAN)).is_err());
    assert!(
        VolCube::from_grid(
            "BAD-EXPIRY",
            &[0.0],
            &[5.0],
            &[SabrParameterData::new(0.03, 0.5, 0.4, -0.2, None).unwrap()],
            &[0.03],
        )
        .is_err()
    );
}

#[test]
fn vol_cube_clamped_queries_propagate_non_finite_coordinates() {
    let p = SabrParameterData::new(0.03, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("FINITE", &[1.0], &[5.0], &[p], &[0.03]).unwrap();
    assert!(
        finstack_quant_models::volatility::get_cube_vol_clamped(
            &cube,
            f64::NAN,
            5.0,
            0.03,
            VolQuoteType::BlackLognormal
        )
        .is_err()
    );
    assert!(
        finstack_quant_models::volatility::get_cube_vol_clamped(
            &cube,
            1.0,
            f64::NAN,
            0.03,
            VolQuoteType::BlackLognormal
        )
        .is_err()
    );
    assert!(
        finstack_quant_models::volatility::get_cube_vol_clamped(
            &cube,
            1.0,
            5.0,
            f64::NAN,
            VolQuoteType::BlackLognormal
        )
        .is_err()
    );
}

#[test]
fn test_vol_cube_serde_requires_interpolation_mode() {
    let json = r#"{
        "id": "MISSING-MODE-CUBE",
        "expiries": [1.0],
        "tenors": [5.0],
        "params": [{"alpha": 0.035, "beta": 0.5, "rho": -0.2, "nu": 0.4}],
        "forwards": [0.03]
    }"#;

    assert!(serde_json::from_str::<VolCube>(json).is_err());
}

#[test]
fn test_vol_cube_serde_rejects_unknown_fields() {
    let json = r#"{
        "id": "STRICT-CUBE",
        "expiries": [1.0],
        "tenors": [5.0],
        "params": [{"alpha": 0.035, "beta": 0.5, "rho": -0.2, "nu": 0.4}],
        "forwards": [0.03],
        "unknown": true
    }"#;

    let result = serde_json::from_str::<VolCube>(json);
    assert!(
        result.is_err(),
        "VolCube wire format should reject unknown fields"
    );
}

#[test]
fn test_vol_cube_vol_at_grid_node() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let fwd = 0.03;
    let cube = VolCube::from_grid("TEST", &[1.0], &[5.0], &[p], &[fwd]).unwrap();
    let strike = 0.03;
    let vol = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        5.0,
        strike,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let expected = 0.20428285508051802;
    assert!(
        (vol - expected).abs() < 1e-14,
        "grid-node vol {vol} != QuantLib {expected}"
    );
}

#[test]
fn test_vol_cube_vol_interpolated() {
    let p_lo = SabrParameterData::new(0.020, 0.5, 0.3, -0.2, None).unwrap();
    let p_hi = SabrParameterData::new(0.050, 0.5, 0.5, -0.2, None).unwrap();
    let cube = VolCube::from_grid(
        "TEST",
        &[1.0, 5.0],
        &[5.0, 10.0],
        &[p_lo, p_lo, p_hi, p_hi],
        &[0.03, 0.04, 0.03, 0.04],
    )
    .unwrap();
    let strike = 0.035;
    let vol_mid = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        3.0,
        7.5,
        strike,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    assert!(vol_mid.is_finite() && vol_mid > 0.0);
}

#[test]
fn test_vol_cube_vol_clamped_extrapolation() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("TEST", &[1.0, 5.0], &[5.0, 10.0], &[p; 4], &[0.03; 4]).unwrap();
    let vol = finstack_quant_models::volatility::get_cube_vol_clamped(
        &cube,
        0.1,
        2.0,
        0.03,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    assert!(vol.is_finite() && vol > 0.0);
}

#[test]
fn test_vol_cube_vol_checked_out_of_bounds() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("TEST", &[1.0, 5.0], &[5.0, 10.0], &[p; 4], &[0.03; 4]).unwrap();
    assert!(
        finstack_quant_models::volatility::get_cube_vol(
            &cube,
            0.1,
            7.0,
            0.03,
            VolQuoteType::BlackLognormal
        )
        .is_err()
    );
    assert!(
        finstack_quant_models::volatility::get_cube_vol(
            &cube,
            3.0,
            2.0,
            0.03,
            VolQuoteType::BlackLognormal
        )
        .is_err()
    );
}

#[test]
fn test_vol_cube_materialize_tenor_slice() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid(
        "TEST",
        &[1.0, 5.0],
        &[5.0, 10.0],
        &[p; 4],
        &[0.03, 0.035, 0.04, 0.045],
    )
    .unwrap();
    let strikes = vec![0.01, 0.02, 0.03, 0.04, 0.05];
    let surface = finstack_quant_models::volatility::materialize_cube_tenor_slice(
        &cube,
        5.0,
        &strikes,
        VolQuoteType::BlackLognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-TENOR",
    )
    .unwrap();
    assert_eq!(surface.expiries(), &[1.0, 5.0]);
    assert_eq!(surface.secondary_values(), &strikes[..]);
    let cube_vol = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        5.0,
        0.03,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let surf_vol = finstack_quant_models::volatility::get_surface_vol(&surface, 1.0, 0.03).unwrap();
    assert!(
        (cube_vol - surf_vol).abs() < 1e-14,
        "materialized surface vol {surf_vol} != cube vol {cube_vol}"
    );
}

#[test]
fn test_vol_cube_materialize_expiry_slice() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid(
        "TEST",
        &[1.0, 5.0],
        &[5.0, 10.0],
        &[p; 4],
        &[0.03, 0.035, 0.04, 0.045],
    )
    .unwrap();
    let strikes = vec![0.02, 0.03, 0.04];
    let surface = finstack_quant_models::volatility::materialize_cube_expiry_slice(
        &cube,
        1.0,
        &strikes,
        VolQuoteType::BlackLognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-EXPIRY",
    )
    .unwrap();
    assert_eq!(surface.expiry(), 1.0);
    assert_eq!(surface.tenors(), &[5.0, 10.0]);
    assert_eq!(surface.strikes(), &strikes[..]);
}

#[test]
fn expiry_slice_preserves_coordinates_through_vol_source() {
    use finstack_quant_models::volatility::{VolSource, materialize_cube_expiry_slice};
    use std::sync::Arc;
    let p0 = SabrParameterData::new(0.1, 1.0, 0.0, 0.0, None).unwrap();
    let p1 = SabrParameterData::new(0.3, 1.0, 0.0, 0.0, None).unwrap();
    let cube = VolCube::from_grid("AXIS", &[1.0], &[5.0, 10.0], &[p0, p1], &[0.03; 2]).unwrap();
    let slice = materialize_cube_expiry_slice(
        &cube,
        1.0,
        &[0.02, 0.03, 0.04],
        VolQuoteType::BlackLognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-EXPIRY",
    )
    .unwrap();
    let serialized = serde_json::to_value(&slice).unwrap();
    assert_eq!(serialized["expiry"], 1.0);
    assert!(serialized.get("expiries").is_none());
    let source = VolSource::CubeExpirySlice(Arc::new(serde_json::from_value(serialized).unwrap()));
    assert!(
        (source
            .quote(
                VolPoint::Slice {
                    expiry: 1.0,
                    tenor: 10.0,
                    strike: 0.03
                },
                VolBoundary::Strict
            )
            .unwrap()
            .sigma
            - 0.3)
            .abs()
            < 1e-14
    );
    assert!(
        (source
            .quote(
                VolPoint::Slice {
                    expiry: 1.0,
                    tenor: 10.0,
                    strike: 0.03
                },
                VolBoundary::Flat
            )
            .unwrap()
            .sigma
            - 0.3)
            .abs()
            < 1e-14
    );
    assert!(
        source
            .quote(
                VolPoint::Slice {
                    expiry: 2.0,
                    tenor: 10.0,
                    strike: 0.03
                },
                VolBoundary::Strict
            )
            .is_err()
    );
    // beta=1 and nu=0 make these two rows exact Black levels 0.1
    // and 0.3. The fixed-expiry total variance midpoint is sqrt(0.05).
    let sampled = materialize_cube_expiry_slice(
        &cube,
        1.,
        &[0.03],
        VolQuoteType::BlackLognormal,
        VolInterpolationMode::TotalVariance,
        "TV-SLICE",
    )
    .unwrap();
    let mut wire = serde_json::to_value(&sampled).unwrap();
    let restored: finstack_quant_core::market_data::surfaces::VolCubeExpirySlice =
        serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(restored.source_cube(), Some(&cube));
    assert_eq!(restored.id().as_str(), "TV-SLICE");
    let mid =
        finstack_quant_models::volatility::get_cube_expiry_slice_vol(&restored, 7.5, 0.03).unwrap();
    assert!((mid - 0.22360679774997896).abs() < 1e-14);
    wire["expiry"] = serde_json::json!(2.);
    assert!(
        serde_json::from_value::<finstack_quant_core::market_data::surfaces::VolCubeExpirySlice>(
            wire
        )
        .is_err()
    );
}

#[test]
fn shifted_cube_retains_its_clock_and_requires_the_exact_output_family() {
    use finstack_quant_core::dates::{DayCount, VolatilityClock};
    use finstack_quant_models::volatility::VolatilityConvention;
    let clock = VolatilityClock::new(
        time::macros::date!(2025 - 01 - 02),
        DayCount::Act365F,
        Default::default(),
    )
    .unwrap();
    // Beta one with no volatility of volatility is exactly Black on displaced rates.
    let params = SabrParameterData::new(0.2, 1.0, 0.0, 0.0, Some(0.02)).unwrap();
    let cube = VolCube::from_grid("DISPLACED", &[1.0], &[5.0], &[params], &[-0.01])
        .unwrap()
        .with_expiry_clock(clock.clone());
    use finstack_quant_models::volatility::{get_cube_vol, get_cube_vol_clamped};
    let black = VolQuoteType::BlackLognormal;
    let shifted = VolQuoteType::ShiftedBlackLognormal;
    assert!(get_cube_vol(&cube, 1.0, 5.0, -0.01, black).is_err());
    assert!(get_cube_vol_clamped(&cube, 2.0, 4.0, -0.01, black).is_err());
    let displaced = get_cube_vol(&cube, 1.0, 5.0, -0.01, shifted).unwrap();
    assert!((displaced - 0.2).abs() < 1e-14);
    let source = VolSource::Cube(Arc::new(cube));
    let point = VolPoint::Cube {
        expiry: 2.0,
        tenor: 4.0,
        strike: -0.01,
        output: VolQuoteType::ShiftedBlackLognormal,
    };
    let quote = source
        .quote(point, VolBoundary::Flat)
        .expect("displaced quote");
    assert!((quote.sigma - 0.2).abs() < 1e-14);
    assert_eq!(quote.expiry_clock, Some(&clock));
    assert_eq!(quote.requested, point);
    assert_eq!(
        quote.effective,
        VolPoint::Cube {
            expiry: 1.0,
            tenor: 5.0,
            strike: -0.01,
            output: VolQuoteType::ShiftedBlackLognormal
        }
    );
    assert_eq!(
        quote.convention,
        VolatilityConvention::ShiftedLognormal { shift: 0.02 }
    );
    assert!(
        quote
            .require_convention(VolatilityConvention::ShiftedLognormal {
                shift: 0.020000000000001
            })
            .is_err()
    );
    assert!(source.quote(point, VolBoundary::Strict).is_err());
    assert!(
        source
            .quote(
                VolPoint::Cube {
                    expiry: 1.0,
                    tenor: 5.0,
                    strike: 0.03,
                    output: VolQuoteType::BlackLognormal
                },
                VolBoundary::Strict
            )
            .is_err()
    );
}

#[test]
fn shifted_materialization_preserves_convention_and_displacement_rows() {
    use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface};
    use finstack_quant_models::volatility::{
        VolSource, VolatilityConvention, materialize_cube_expiry_slice,
        materialize_cube_tenor_slice,
    };
    use std::sync::Arc;
    let p0 = SabrParameterData::new(0.2, 1.0, 0.0, 0.0, Some(0.02)).unwrap();
    let p1 = SabrParameterData::new(0.2, 1.0, 0.0, 0.0, Some(0.04)).unwrap();
    let cube = VolCube::from_grid("SHIFT", &[1.0, 3.0], &[5.0], &[p0, p1], &[0.03; 2]).unwrap();
    let surface = materialize_cube_tenor_slice(
        &cube,
        5.0,
        &[0.02, 0.03, 0.04],
        VolQuoteType::ShiftedBlackLognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-TENOR",
    )
    .unwrap();
    assert_eq!(surface.quote_type(), VolQuoteType::ShiftedBlackLognormal);
    assert!(
        surface
            .require_quote_type(VolQuoteType::BlackLognormal)
            .is_err()
    );
    assert_eq!(surface.displacements(), Some(&[0.02, 0.04][..]));
    let variance = materialize_cube_tenor_slice(
        &cube,
        5.0,
        &[0.03],
        VolQuoteType::ShiftedBlackLognormal,
        VolInterpolationMode::TotalVariance,
        "SABR-TENOR-VARIANCE",
    )
    .unwrap();
    let variance = VolSource::Surface(Arc::new(variance));
    let quote = |expiry| {
        variance.quote(
            VolPoint::Strike {
                expiry,
                strike: 0.03,
            },
            VolBoundary::Strict,
        )
    };
    assert_eq!(
        quote(1.0).unwrap().convention,
        VolatilityConvention::ShiftedLognormal { shift: 0.02 }
    );
    assert_eq!(
        quote(3.0).unwrap().convention,
        VolatilityConvention::ShiftedLognormal { shift: 0.04 }
    );
    assert!(quote(2.0).is_err());
    let restored: VolSurface =
        serde_json::from_str(&serde_json::to_string(&surface).unwrap()).unwrap();
    for artifact in [
        restored,
        surface
            .apply_bucket_bump(
                Some(&[1.0]),
                Some(&[0.03]),
                finstack_quant_core::market_data::bumps::BumpSpec::multiplier(1.01),
            )
            .unwrap(),
        surface
            .apply_bucket_bump(
                None,
                None,
                finstack_quant_core::market_data::bumps::BumpSpec::multiplier(1.01),
            )
            .unwrap(),
    ] {
        assert_eq!(artifact.displacements(), surface.displacements());
        let source = VolSource::Surface(Arc::new(artifact));
        assert!(
            source
                .quote(
                    VolPoint::Tenor {
                        expiry: 2.0,
                        tenor: 5.0
                    },
                    VolBoundary::Strict
                )
                .is_err()
        );
        assert!(
            source
                .quote(
                    VolPoint::Strike {
                        expiry: 2.0,
                        strike: 0.03
                    },
                    VolBoundary::Strict
                )
                .is_err()
        );
        assert!(
            source
                .quote(
                    VolPoint::Strike {
                        expiry: 2.0,
                        strike: 0.03
                    },
                    VolBoundary::Flat
                )
                .is_err()
        );
        for (expiry, shift) in [(1.0, 0.02), (3.0, 0.04)] {
            assert_eq!(
                source
                    .quote(
                        VolPoint::Strike {
                            expiry,
                            strike: 0.03
                        },
                        VolBoundary::Strict
                    )
                    .unwrap()
                    .convention,
                VolatilityConvention::ShiftedLognormal { shift }
            );
            assert!(
                source
                    .quote(
                        VolPoint::Strike {
                            expiry,
                            strike: 0.03
                        },
                        VolBoundary::Flat
                    )
                    .is_ok()
            );
        }
    }
    let slice = materialize_cube_expiry_slice(
        &cube,
        1.0,
        &[0.03],
        VolQuoteType::ShiftedBlackLognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-EXPIRY",
    )
    .unwrap();
    let source = VolSource::CubeExpirySlice(Arc::new(slice));
    assert_eq!(
        source
            .quote(
                VolPoint::Slice {
                    expiry: 1.0,
                    tenor: 5.0,
                    strike: 0.03
                },
                VolBoundary::Strict
            )
            .unwrap()
            .convention,
        VolatilityConvention::ShiftedLognormal { shift: 0.02 }
    );
    assert!(
        (source
            .quote(
                VolPoint::Slice {
                    expiry: 1.0,
                    tenor: 5.0,
                    strike: 0.03
                },
                VolBoundary::Strict
            )
            .unwrap()
            .sigma
            - 0.2)
            .abs()
            < 1e-14
    );
}

#[test]
fn materialized_expiry_slice_interpolates_direct_vol_along_tenor() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("TEST", &[1.0], &[1.0, 4.0], &[p; 2], &[0.02, 0.05])
        .unwrap()
        .with_interpolation_mode(
            finstack_quant_core::market_data::surfaces::VolInterpolationMode::TotalVariance,
        );
    let strike = 0.03;
    let surface = finstack_quant_models::volatility::materialize_cube_expiry_slice(
        &cube,
        1.0,
        &[strike],
        VolQuoteType::BlackLognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-EXPIRY",
    )
    .unwrap();
    let tenor = 2.5;
    let low = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        1.0,
        strike,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let high = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        4.0,
        strike,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    assert!(
        (finstack_quant_models::volatility::get_cube_expiry_slice_vol(&surface, 1.0, strike)
            .unwrap()
            - low)
            .abs()
            < 1e-14
    );
    assert!(
        (finstack_quant_models::volatility::get_cube_expiry_slice_vol(&surface, 4.0, strike)
            .unwrap()
            - high)
            .abs()
            < 1e-14
    );

    // Independent 80-digit exact CEV endpoint quotes and their midpoint.
    assert!((low - 0.22861860718582905).abs() < 1e-14);
    assert!((high - 0.22370348389070108).abs() < 1e-14);
    let direct_vol_interpolation = 0.22616104553826508;
    let materialized =
        finstack_quant_models::volatility::get_cube_expiry_slice_vol(&surface, tenor, strike)
            .unwrap();
    assert!(
        (materialized - direct_vol_interpolation).abs() < 1e-14,
        "materialized tenor interpolation {materialized} must use direct vol {direct_vol_interpolation}"
    );
}

#[test]
fn normal_sabr_clamped_path_rejects_nonpositive_shifted_levels() {
    let cev = SabrParameterData::new(0.01, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("CEV", &[1.0], &[2.0], &[cev], &[-0.01]).unwrap();
    assert!(
        finstack_quant_models::volatility::get_cube_vol_clamped(
            &cube,
            1.0,
            2.0,
            -0.01,
            VolQuoteType::Normal
        )
        .is_err()
    );

    let normal = SabrParameterData::new(0.01, 0.0, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("NORMAL", &[1.0], &[2.0], &[normal], &[-0.01]).unwrap();
    assert!(
        finstack_quant_models::volatility::get_cube_vol_clamped(
            &cube,
            1.0,
            2.0,
            -0.02,
            VolQuoteType::Normal
        )
        .is_ok()
    );
}

use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_models::volatility::VolSource;
use std::sync::Arc;

#[test]
fn test_vol_source_cube() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("TEST", &[1.0, 5.0], &[5.0, 10.0], &[p; 4], &[0.03; 4]).unwrap();
    let provider = VolSource::Cube(Arc::new(cube));
    let vol = provider
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.03,
                output: VolQuoteType::BlackLognormal,
            },
            VolBoundary::Strict,
        )
        .unwrap()
        .sigma;
    assert!(vol.is_finite() && vol > 0.0);
}

#[test]
fn test_vol_source_surface_rejects_unrelated_tenor() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface = VolSurface::builder("TEST")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[0.02, 0.03, 0.04])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.21, 0.22])
        .row(&[0.19, 0.20, 0.21])
        .build()
        .unwrap();
    let provider = VolSource::Surface(Arc::new(surface));
    let point = VolPoint::Strike {
        expiry: 1.5,
        strike: 0.03,
    };
    let quote = provider.quote(point, VolBoundary::Strict).unwrap();
    // Linear midpoint between 21% and 20% at the exact strike.
    assert!((quote.sigma - 0.205).abs() < 1e-14);
    assert_eq!(quote.requested, point);
    assert_eq!(quote.effective, point);
    assert!(quote.expiry_clock.is_none());
    assert!(
        provider
            .quote(
                VolPoint::Tenor {
                    expiry: 1.5,
                    tenor: 999.0
                },
                VolBoundary::Strict
            )
            .is_err()
    );
}

// MarketContext integration tests (Task 6)

#[test]
fn test_market_context_cube_builds_vol_source() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("USD-SWPT", &[1.0], &[5.0], &[p], &[0.03]).unwrap();
    let ctx = MarketContext::new().insert_vol_cube(cube);
    let retrieved = ctx.get_vol_cube("USD-SWPT").unwrap();
    assert_eq!(retrieved.id().as_str(), "USD-SWPT");
    let provider = VolSource::Cube(retrieved);
    let vol = provider
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.03,
                output: VolQuoteType::BlackLognormal,
            },
            VolBoundary::Strict,
        )
        .unwrap()
        .sigma;
    assert!(vol.is_finite() && vol > 0.0);
}

#[test]
fn test_market_context_surface_builds_vol_source() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface = VolSurface::builder("EQ-VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2, 0.2])
        .row(&[0.2, 0.2])
        .build()
        .unwrap();
    let ctx = MarketContext::new().insert_surface(surface);
    let provider = VolSource::Surface(ctx.get_surface("EQ-VOL").unwrap());
    let interior = provider
        .quote(
            VolPoint::Strike {
                expiry: 1.5,
                strike: 95.0,
            },
            VolBoundary::Flat,
        )
        .expect("interior vol");
    assert_eq!(interior.sigma, 0.2);
    assert_eq!(interior.effective, interior.requested);
    let quote = provider
        .quote(
            VolPoint::Strike {
                expiry: 3.0,
                strike: 85.0,
            },
            VolBoundary::Flat,
        )
        .expect("clamped vol");
    assert_eq!(quote.sigma, 0.2);
    assert_eq!(
        quote.effective,
        VolPoint::Strike {
            expiry: 2.0,
            strike: 90.0
        }
    );
    assert_eq!(
        quote.requested,
        VolPoint::Strike {
            expiry: 3.0,
            strike: 85.0
        }
    );
    assert_eq!(quote.source.get_id().as_str(), "EQ-VOL");
}

#[test]
fn test_market_context_stats_includes_vol_cubes() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("TEST", &[1.0], &[5.0], &[p], &[0.03]).unwrap();
    let ctx = MarketContext::new().insert_vol_cube(cube);
    assert_eq!(ctx.stats().vol_cube_count, 1);
}

// Normal (Bachelier) vol quoting tests

use finstack_quant_models::closed_form::{IvControls, OptionModel, implied_vol};
use finstack_quant_models::closed_form::{black_shifted_price, black76_price};

/// Positive-rates consistency: the Hagan normal vol from the cube must agree
/// with the exact Bachelier vol implied from the Black price computed with the
/// cube's lognormal quote. Both Hagan expansions are O(T) asymptotic
/// approximations of the same SABR dynamics truncated differently, so the two
/// quotes are price-equivalent only up to the expansion error — a 1% relative
/// tolerance comfortably covers it for moderate vols/expiries.
#[test]
fn test_vol_cube_vol_normal_price_consistency_positive_rates() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let fwd = 0.03;
    let cube = VolCube::from_grid("TEST", &[1.0], &[5.0], &[p], &[fwd]).unwrap();
    let t = 1.0;

    // Independent 80-digit exact CEV quotes, Gaussian Black premiums, and
    // Bachelier price inversions by bisection.
    for (strike, black, normal, premium, equivalent) in [
        (
            0.02,
            0.2563015787394185,
            0.006308143821142645,
            0.010151311271645196,
            0.006303939057098743,
        ),
        (
            0.025,
            0.22465742589316445,
            0.006149662896545556,
            0.005721929856968664,
            0.006148093734570362,
        ),
        (
            0.03,
            0.20428285508051802,
            0.0061181715304190806,
            0.00244066744414771,
            0.006117846024472027,
        ),
        (
            0.035,
            0.1935510251813803,
            0.006268200040444816,
            0.0007565718737341824,
            0.006268197842545063,
        ),
        (
            0.045,
            0.1909711092627373,
            0.007055183536572211,
            4.240820686790324e-05,
            0.007054184235159254,
        ),
    ] {
        let sigma_ln = finstack_quant_models::volatility::get_cube_vol(
            &cube,
            1.0,
            5.0,
            strike,
            VolQuoteType::BlackLognormal,
        )
        .unwrap();
        let sigma_n = finstack_quant_models::volatility::get_cube_vol(
            &cube,
            1.0,
            5.0,
            strike,
            VolQuoteType::Normal,
        )
        .unwrap();
        assert!(sigma_n.is_finite() && sigma_n > 0.0);

        // Exact conversion through price space
        let price = black76_price(
            fwd,
            strike,
            sigma_ln,
            t,
            finstack_quant_models::types::OptionType::Call,
        )
        .expect("valid option inputs");
        let sigma_n_exact = implied_vol(
            &OptionModel::Bachelier {
                forward: fwd,
                strike,
                expiry: t,
                is_call: true,
            },
            price,
            &IvControls::new(1.0, 1e-15, 150, 0.0, 1e-8).unwrap(),
        )
        .unwrap();

        assert!((sigma_ln - black).abs() < 1e-12);
        assert!((sigma_n - normal).abs() < 1e-12);
        assert!((price - premium).abs() < 1e-12);
        assert!((sigma_n_exact - equivalent).abs() < 1e-10);
        let rel = (sigma_n - equivalent).abs() / equivalent;
        assert!(
            rel < 0.01,
            "strike {strike}: Hagan normal {sigma_n} vs price-implied {sigma_n_exact} (rel {rel})"
        );
    }
}

/// Negative-rate point with shifted SABR: the normal vol is finite/positive
/// and price-consistent with the lognormal quote evaluated on the shifted
/// forward/strike (shifted-Black price -> exact Bachelier implied vol).
/// Tolerance as above: the two Hagan expansions differ at their truncation
/// order, ~1% relative for these inputs.
#[test]
fn test_vol_cube_vol_normal_negative_rates_with_shift() {
    let shift = 0.02;
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, Some(shift)).unwrap();
    let fwd = -0.005;
    let cube = VolCube::from_grid("EUR-SWPT", &[1.0], &[5.0], &[p], &[fwd]).unwrap();
    let t = 1.0;
    let strike = -0.002;

    let sigma_n = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        5.0,
        strike,
        VolQuoteType::Normal,
    )
    .unwrap();
    assert!(sigma_n.is_finite() && sigma_n > 0.0);

    // Lognormal quote applies to the shifted model: price with shifted Black.
    let sigma_ln = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        5.0,
        strike,
        VolQuoteType::ShiftedBlackLognormal,
    )
    .unwrap();
    let price = black_shifted_price(
        fwd,
        strike,
        sigma_ln,
        t,
        shift,
        finstack_quant_models::types::OptionType::Call,
    )
    .expect("valid option inputs");
    let sigma_n_exact = implied_vol(
        &OptionModel::Bachelier {
            forward: fwd,
            strike,
            expiry: t,
            is_call: true,
        },
        price,
        &IvControls::new(1.0, 1e-15, 150, 0.0, 1e-8).unwrap(),
    )
    .unwrap();

    // Independent 80-digit exact CEV quotes, shifted Black premium, and
    // Bachelier price inversion by bisection.
    assert!((sigma_ln - 0.27170058993720275).abs() < 1e-12);
    assert!((sigma_n - 0.004456940486455127).abs() < 1e-12);
    assert!((price - 0.0006663229171362168).abs() < 1e-12);
    let equivalent = 0.004456972841365191;
    assert!((sigma_n_exact - equivalent).abs() < 1e-10);
    let rel = (sigma_n - equivalent).abs() / equivalent;
    assert!(
        rel < 0.01,
        "Hagan normal {sigma_n} vs shifted-Black price-implied {sigma_n_exact} (rel {rel})"
    );
}

/// ATM: sigma_N ~= sigma_LN * F (standard first-order ATM approximation; the
/// exact relation carries a 1 - sigma_LN^2 T / 24 correction, ~0.2% here, so
/// a 1% relative tolerance is ample).
#[test]
fn test_vol_cube_vol_normal_atm_approximation() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let fwd = 0.03;
    let cube = VolCube::from_grid("TEST", &[1.0], &[5.0], &[p], &[fwd]).unwrap();

    let sigma_ln = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        5.0,
        fwd,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let sigma_n =
        finstack_quant_models::volatility::get_cube_vol(&cube, 1.0, 5.0, fwd, VolQuoteType::Normal)
            .unwrap();

    assert!((sigma_ln - 0.20428285508051802).abs() < 1e-12);
    assert!((sigma_n - 0.0061181715304190806).abs() < 1e-12);
    let approx = 0.00612848565241554;
    let rel = (sigma_n - approx).abs() / approx;
    assert!(
        rel < 0.01,
        "ATM normal {sigma_n} vs lognormal*F {approx} (rel {rel})"
    );
}

/// Degenerate point: beta > 0 with a cross-zero (negative forward, positive
/// strike) quote and no shift is refused by both checked and clamped paths.
#[test]
fn test_vol_cube_vol_normal_rejects_degenerate_point() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let fwd = -0.01; // cross-zero vs positive strike, beta = 0.5, no shift
    let cube = VolCube::from_grid("BAD", &[1.0], &[5.0], &[p], &[fwd]).unwrap();

    assert!(
        finstack_quant_models::volatility::get_cube_vol(
            &cube,
            1.0,
            5.0,
            0.02,
            VolQuoteType::Normal
        )
        .is_err()
    );

    assert!(
        finstack_quant_models::volatility::get_cube_vol_clamped(
            &cube,
            1.0,
            5.0,
            0.02,
            VolQuoteType::Normal
        )
        .is_err()
    );
}

#[test]
fn test_vol_cube_materialize_tenor_slice_normal() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid(
        "TEST",
        &[1.0, 5.0],
        &[5.0, 10.0],
        &[p; 4],
        &[0.03, 0.035, 0.04, 0.045],
    )
    .unwrap();
    let strikes = vec![0.02, 0.03, 0.04];
    let surface = finstack_quant_models::volatility::materialize_cube_tenor_slice(
        &cube,
        5.0,
        &strikes,
        VolQuoteType::Normal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-TENOR",
    )
    .unwrap();
    assert_eq!(surface.quote_type(), VolQuoteType::Normal);
    assert_eq!(surface.expiries(), &[1.0, 5.0]);

    let cube_vol = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        5.0,
        0.03,
        VolQuoteType::Normal,
    )
    .unwrap();
    let surf_vol = finstack_quant_models::volatility::get_surface_vol(&surface, 1.0, 0.03).unwrap();
    assert!(
        (cube_vol - surf_vol).abs() < 1e-14,
        "materialized normal surface vol {surf_vol} != cube normal vol {cube_vol}"
    );
}

#[test]
fn test_vol_cube_materialize_expiry_slice_normal() {
    let p = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid(
        "TEST",
        &[1.0, 5.0],
        &[5.0, 10.0],
        &[p; 4],
        &[0.03, 0.035, 0.04, 0.045],
    )
    .unwrap();
    let strikes = vec![0.02, 0.03, 0.04];
    let surface = finstack_quant_models::volatility::materialize_cube_expiry_slice(
        &cube,
        1.0,
        &strikes,
        VolQuoteType::Normal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-EXPIRY",
    )
    .unwrap();
    assert_eq!(surface.quote_type(), VolQuoteType::Normal);
    assert_eq!(surface.expiry(), 1.0);
    assert_eq!(surface.tenors(), &[5.0, 10.0]);
}

#[test]
fn zero_vol_of_vol_cube_preserves_the_exact_black_limit() {
    use finstack_quant_models::volatility::get_cube_vol;

    let node = SabrParameterData::new(0.2, 1.0, 0.0, -0.5, None).unwrap();
    for mode in [
        VolInterpolationMode::Vol,
        VolInterpolationMode::TotalVariance,
    ] {
        let cube = VolCube::from_grid("BLACK", &[1.0, 5.0], &[2.0, 10.0], &[node; 4], &[0.03; 4])
            .unwrap()
            .with_interpolation_mode(mode);
        for expiry in [1.0, 3.0, 5.0] {
            for tenor in [2.0, 6.0, 10.0] {
                for strike in [0.02, 0.03, 0.04] {
                    let vol =
                        get_cube_vol(&cube, expiry, tenor, strike, VolQuoteType::BlackLognormal)
                            .unwrap();
                    assert!(
                        (vol - 0.2).abs() < 1e-14,
                        "{expiry}x{tenor}, K={strike}: {vol}"
                    );
                }
            }
        }
    }
}

#[test]
fn cube_lookups_agree_on_explicit_quote_conventions() {
    use finstack_quant_models::volatility::{
        VolSource, VolatilityConvention, get_cube_vol, get_cube_vol_clamped,
    };
    use std::sync::Arc;

    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Outcome {
        Quote(f64),
        Validation(String),
    }
    #[derive(serde::Deserialize)]
    struct Row {
        expiry: f64,
        tenor: f64,
        strike: f64,
        vol: [Outcome; 2],
        variance: [Outcome; 2],
    }
    #[derive(serde::Deserialize)]
    struct Scenario {
        beta: f64,
        alphas: [f64; 4],
        shift: Option<f64>,
        forwards: [f64; 4],
        rows: [Row; 12],
    }
    // Independent 80-digit exact CEV reference including invalid effective levels.
    // Regenerate with goldens.generators.academic.sabr_smile_reference --write-cube-panel.
    // Vol interpolates parameters. TotalVariance interpolates the two
    // tenor-interpolated smile variances across expiries.
    let cases: [Scenario; 6] =
        serde_json::from_str(include_str!("../fixtures/sabr_cube_quotes.json")).unwrap();
    for Scenario {
        beta,
        alphas,
        shift,
        forwards,
        rows,
    } in cases
    {
        let nodes: Vec<_> = alphas
            .into_iter()
            .zip([(-0.2, 0.4), (-0.1, 0.5), (-0.3, 0.35), (0.1, 0.6)])
            .map(|(alpha, (rho, nu))| SabrParameterData::new(alpha, beta, nu, rho, shift).unwrap())
            .collect();
        for mode in [
            VolInterpolationMode::Vol,
            VolInterpolationMode::TotalVariance,
        ] {
            let cube = VolCube::from_grid("EXPLICIT", &[1.0, 5.0], &[2.0, 10.0], &nodes, &forwards)
                .unwrap()
                .with_interpolation_mode(mode);
            let source = VolSource::Cube(Arc::new(cube.clone()));
            let black = shift.map_or(VolatilityConvention::Lognormal, |shift| {
                VolatilityConvention::ShiftedLognormal { shift }
            });
            for row in &rows {
                let (expiry, tenor, strike) = (row.expiry, row.tenor, row.strike);
                assert!(
                    source
                        .quote(VolPoint::Tenor { expiry, tenor }, VolBoundary::Strict)
                        .is_err()
                );
                let output = if shift.is_some() {
                    VolQuoteType::ShiftedBlackLognormal
                } else {
                    VolQuoteType::BlackLognormal
                };
                let targets = match mode {
                    VolInterpolationMode::Vol => &row.vol,
                    VolInterpolationMode::TotalVariance => &row.variance,
                };
                for ((convention, actual), target) in [
                    (
                        output,
                        source
                            .quote(
                                VolPoint::Cube {
                                    expiry,
                                    tenor,
                                    strike,
                                    output,
                                },
                                VolBoundary::Strict,
                            )
                            .and_then(|q| q.require_convention(black))
                            .map(|q| q.sigma),
                    ),
                    (
                        VolQuoteType::Normal,
                        source
                            .quote(
                                VolPoint::Cube {
                                    expiry,
                                    tenor,
                                    strike,
                                    output: VolQuoteType::Normal,
                                },
                                VolBoundary::Strict,
                            )
                            .and_then(|q| q.require_convention(VolatilityConvention::Normal))
                            .map(|q| q.sigma),
                    ),
                ]
                .into_iter()
                .zip(targets)
                {
                    let checked = get_cube_vol(&cube, expiry, tenor, strike, convention);
                    let clamped = get_cube_vol_clamped(&cube, expiry, tenor, strike, convention);
                    match target {
                        Outcome::Quote(expected) => {
                            let value = checked.unwrap();
                            assert!(
                                (value - expected).abs() < 1e-12,
                                "{mode:?} {convention:?} {expiry}x{tenor} strike {strike}, got {value}, expected {expected}"
                            );
                            assert_eq!(actual.unwrap().to_bits(), value.to_bits());
                            assert_eq!(clamped.unwrap().to_bits(), value.to_bits());
                        }
                        Outcome::Validation(reason) => {
                            for result in [actual, checked, clamped] {
                                assert!(
                                    matches!(result,Err(finstack_quant_core::Error::Validation(ref message)) if message.contains(reason.as_str())),
                                    "expected {reason}, got {result:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn vol_cube_materialization_retains_clock_and_rejects_incompatible_shifts() {
    use finstack_quant_core::dates::{DayCount, VolatilityClock};
    use finstack_quant_models::volatility::{
        get_cube_vol, materialize_cube_expiry_slice, materialize_cube_tenor_slice,
    };

    let clock = VolatilityClock::new(
        time::macros::date!(2025 - 01 - 01),
        DayCount::Act365F,
        Default::default(),
    )
    .unwrap();
    let unshifted = SabrParameterData::new(0.2, 1.0, 0.0, 0.0, None).unwrap();
    let shifted = SabrParameterData::new(0.2, 1.0, 0.0, 0.0, Some(0.0)).unwrap();
    let cube = VolCube::from_grid("C", &[1.0, 2.0], &[5.0], &[unshifted, shifted], &[0.03; 2])
        .unwrap()
        .with_expiry_clock(clock.clone());
    let cube: VolCube = serde_json::from_str(&serde_json::to_string(&cube).unwrap()).unwrap();
    assert_eq!(cube.expiry_clock(), Some(&clock));
    let black = VolQuoteType::BlackLognormal;
    let normal = VolQuoteType::Normal;
    assert!(get_cube_vol(&cube, 1.0, 5.0, 0.03, black).is_ok());
    assert!(get_cube_vol(&cube, 1.5, 5.0, 0.03, black).is_err());
    assert!(
        get_cube_vol(
            &cube
                .clone()
                .with_interpolation_mode(VolInterpolationMode::TotalVariance),
            1.5,
            5.0,
            0.03,
            black
        )
        .is_err()
    );
    assert!(
        materialize_cube_tenor_slice(
            &cube,
            5.0,
            &[0.03],
            black,
            VolInterpolationMode::Vol,
            "SABR-TENOR"
        )
        .is_err()
    );
    assert!(
        materialize_cube_tenor_slice(
            &cube,
            4.0,
            &[0.03],
            normal,
            VolInterpolationMode::Vol,
            "SABR-TENOR"
        )
        .is_err()
    );
    assert!(
        materialize_cube_expiry_slice(
            &cube,
            0.5,
            &[0.03],
            normal,
            finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            "SABR-EXPIRY"
        )
        .is_err()
    );
    let surface = materialize_cube_tenor_slice(
        &cube,
        5.0,
        &[0.03],
        normal,
        VolInterpolationMode::TotalVariance,
        "SABR-TENOR",
    )
    .unwrap();
    assert_eq!(surface.expiry_clock(), Some(&clock));
    assert_eq!(
        surface.interpolation_mode(),
        VolInterpolationMode::TotalVariance
    );
    let slice = materialize_cube_expiry_slice(
        &cube,
        2.0,
        &[0.03],
        normal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        "SABR-EXPIRY",
    )
    .unwrap();
    assert_eq!(slice.expiry_clock(), Some(&clock));
}

#[test]
fn mixed_beta_nodes_preserve_endpoints_and_reject_midpoint_queries() {
    use finstack_quant_models::volatility::get_cube_vol;
    let left = SabrParameterData::new(0.04, 0.5, 0.0, 0.0, None).unwrap();
    let right = SabrParameterData::new(0.2, 1.0, 0.0, 0.0, None).unwrap();
    let cube =
        VolCube::from_grid("MIXED", &[1.0], &[5.0, 10.0], &[left, right], &[0.04; 2]).unwrap();
    let vol = |tenor| get_cube_vol(&cube, 1.0, tenor, 0.04, VolQuoteType::BlackLognormal);
    assert!((vol(5.0).unwrap() - 0.20008333333333).abs() < 1e-12);
    assert!((vol(10.0).unwrap() - 0.20).abs() < 1e-12);
    for tenor in [7.5, 7.50000001] {
        assert!(
            vol(tenor)
                .unwrap_err()
                .to_string()
                .contains("different beta")
        );
    }
    let right = SabrParameterData::new(0.08, 0.5, 0.0, 0.0, None).unwrap();
    let cube =
        VolCube::from_grid("COMMON", &[1.0], &[5.0, 10.0], &[left, right], &[0.04; 2]).unwrap();
    let vol = |tenor| get_cube_vol(&cube, 1.0, tenor, 0.04, VolQuoteType::BlackLognormal).unwrap();
    assert!((vol(7.5) - vol(7.50000001)).abs() < 1e-8);
}

#[test]
fn black_limit_expiry_slice_preserves_the_selected_interpolation_law() {
    use finstack_quant_models::volatility::{
        get_cube_expiry_slice_vol, get_cube_vol, materialize_cube_expiry_slice,
    };
    // CORE-MARKET-16. At beta=1 and nu=0, Black sigma equals alpha.
    // Independent midpoint references are the arithmetic mean and sqrt(0.07).
    let low = SabrParameterData::new(0.1, 1.0, 0.0, 0.0, None).unwrap();
    let high = SabrParameterData::new(0.3, 1.0, 0.0, 0.0, None).unwrap();
    let cube = VolCube::from_grid(
        "BLACK",
        &[1.0, 3.0],
        &[1.0, 5.0],
        &[low, low, high, high],
        &[0.03; 4],
    )
    .unwrap();
    for (mode, expected) in [
        (VolInterpolationMode::Vol, 0.2),
        (VolInterpolationMode::TotalVariance, 0.2645751311064591),
    ] {
        let cube = cube.clone().with_interpolation_mode(mode);
        let convention = VolQuoteType::BlackLognormal;
        let sigma = get_cube_vol(&cube, 2.0, 3.0, 0.03, convention).unwrap();
        assert!((sigma - expected).abs() < 1e-14);
        let slice = materialize_cube_expiry_slice(
            &cube,
            2.0,
            &[0.03],
            convention,
            finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            "SABR-EXPIRY",
        )
        .unwrap();
        for tenor in [1.0, 3.0, 5.0] {
            let value = get_cube_expiry_slice_vol(&slice, tenor, 0.03).unwrap();
            assert!((value - expected).abs() < 1e-14);
        }
    }
}
