//! Production audit regressions against explicit quote conventions and formulas.
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface};
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationRequest, SabrFitControls, SabrFitMode,
};
use finstack_quant_models::volatility::{VolBoundary, VolPoint, VolatilityConvention};
use finstack_quant_models::volatility::{
    VolSource,
    sabr::{SabrCalibrator, SabrParameters},
};
use std::sync::Arc;

#[test]
fn m1_hull_white_node_bond_uses_centered_state() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
    let curve = DiscountCurve::builder("HW")
        .base_date(Date::from_calendar_date(2025, time::Month::January, 1).expect("date"))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.98), (3.0, 0.85), (10.0, 0.55)])
        .build()
        .expect("curve");
    let kappa: f64 = 0.07;
    let sigma: f64 = 0.025;
    for steps in [20, 80] {
        let tree = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::new(kappa, sigma, steps),
            &curve,
            5.0,
            &[1.0],
        )
        .expect("tree");
        let step = tree.step_at_time(1.0).expect("step");
        let middle = tree.num_nodes(step).expect("valid lattice index") / 2;
        // QuantLib HullWhite::A and analytical FittingParameter, evaluated
        // at the centered OU state x=0, independently of lattice alpha.
        let expected = 0.8659951660489992;
        let actual = tree
            .bond_price(step, middle, 3.0, &curve)
            .expect("valid node bond");
        assert!(
            (actual - expected).abs() < 1e-12,
            "steps={steps}, actual={actual}, expected={expected}"
        );
    }
}

#[test]
fn m1_scheduled_hw_bond_matches_integrated_ou_moments() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
    use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
    let curve = DiscountCurve::flat(
        "HW",
        Date::from_calendar_date(2025, time::Month::January, 1).expect("date"),
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("curve");
    let t = 2.0_f64;
    // 60-digit Decimal evaluation of the two piecewise OU integrals.
    for (kappa, expected) in [(1e-12, 0.9696452461472767), (0.07, 0.96975237552656)] {
        let schedule =
            PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, 0.025]).expect("schedule");
        let tree = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::scheduled(kappa, schedule, 40),
            &curve,
            5.0,
            &[t],
        )
        .expect("tree");
        let step = tree.step_at_time(t).expect("step");
        let actual = tree
            .bond_price(
                step,
                tree.num_nodes(step).expect("valid lattice index") / 2,
                3.0,
                &curve,
            )
            .expect("valid node bond");
        assert!(
            (actual - expected).abs() < 1e-11,
            "kappa={kappa}: actual={actual}, expected={expected}"
        );
    }
}

#[test]
fn b2_black_lookup_rejects_normal_surface() {
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurfaceAxis};
    let surface = VolSurface::builder("NORMAL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[1.0])
        .secondary_values(&[0.01])
        .row(&[0.008])
        .build()
        .expect("surface");
    let source = VolSource::Surface(Arc::new(surface));
    assert!(
        source
            .quote(
                VolPoint::Strike {
                    expiry: 1.0,
                    strike: 0.01
                },
                VolBoundary::Strict
            )
            .expect("quote")
            .require_convention(VolatilityConvention::Lognormal)
            .is_err()
    );
    assert_eq!(
        source
            .quote(
                VolPoint::Strike {
                    expiry: 1.0,
                    strike: 0.01
                },
                VolBoundary::Strict
            )
            .expect("quote")
            .require_convention(VolatilityConvention::Normal)
            .expect("normal")
            .sigma,
        0.008
    );
}

#[test]
fn b4_normal_sabr_smile_is_translation_invariant_across_zero() {
    // Hagan beta=0, as independently implemented by Strata's
    // SabrHaganNormalVolatilityFormula.volatilityBeta0 (B.70a):
    // alpha * z / log((sqrt(1-2*rho*z+z*z)+z-rho)/(1-rho)) * time correction.
    let alpha: f64 = 0.008;
    let nu: f64 = 0.6;
    let rho: f64 = -0.35;
    let t: f64 = 2.0;
    let expected = 0.008025236866337973;
    let params = SabrParameters::new(alpha, 0.0, nu, rho, None).expect("params");
    for (f, k) in [(-0.02, -0.015), (-0.002, 0.003), (0.01, 0.015)] {
        let model = params
            .implied_vol(
                f,
                k,
                t,
                finstack_quant_models::volatility::VolatilityConvention::Normal,
            )
            .expect("model");
        let expansion = finstack_quant_models::volatility::sabr::SabrSmile::new(
            params.clone(),
            f,
            t,
            finstack_quant_models::volatility::VolatilityConvention::Normal,
        )
        .expect("smile")
        .implied_vol(k)
        .expect("expansion");
        assert!(
            (model - expected).abs() < 1e-12,
            "F={f}, model={model}, expected={expected}"
        );
        assert!(
            (expansion - expected).abs() < 1e-12,
            "F={f}, expansion={expansion}, expected={expected}"
        );
    }
}

#[test]
fn b5_default_sabr_calibration_controls_relative_quote_error() {
    // Offline Hagan B.70a via asinh for beta zero, nu .7, rho -.4.
    // Alpha .004 and .04 respectively. Enforce a 1 bp relative fit.
    for (forward, strikes, quotes) in [
        (
            0.02,
            [0.005, 0.0125, 0.02, 0.0275, 0.035],
            [
                0.007505603288896332,
                0.005810730912488577,
                0.004248266666666667,
                0.004282785509846944,
                0.005456679603413189,
            ],
        ),
        (
            0.2,
            [0.05, 0.125, 0.2, 0.275, 0.35000000000000003],
            [
                0.07505603288896331,
                0.05810730912488578,
                0.04248266666666667,
                0.042827855098469425,
                0.05456679603413189,
            ],
        ),
    ] {
        let fitted = SabrCalibrator::new(SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        })
        .expect("fit controls")
        .calibrate(&SabrCalibrationRequest {
            forward,
            strikes: strikes.to_vec(),
            market_vols: quotes.to_vec(),
            time_to_expiry: 2.0,
            beta: 0.0,
            convention: finstack_quant_models::volatility::VolatilityConvention::Normal,
            shift: None,
            mode: SabrFitMode::Free,
            max_abs_quote_error: 1e-4,
            companion_quotes: vec![],
        })
        .expect("fit");
        for (k, target) in strikes.into_iter().zip(quotes) {
            let vol = fitted
                .parameters
                .implied_vol(
                    forward,
                    k,
                    2.0,
                    finstack_quant_models::volatility::VolatilityConvention::Normal,
                )
                .expect("fit quote");
            assert!(
                (vol / target - 1.0).abs() <= 1e-4,
                "F={forward}, K={k}, quote={target}, actual={vol}"
            );
        }
    }
}

#[test]
fn b2_black_and_normal_outputs_are_distinct_for_beta_zero_cube() {
    use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
    let p = SabrParameterData::new(0.008, 0.0, 0.3, 0.0, None).expect("params");
    let cube = VolCube::from_grid("NORMAL", &[1.0], &[5.0], &[p], &[0.02]).expect("cube");
    let source = VolSource::Cube(Arc::new(cube));
    assert!(
        source
            .quote(
                VolPoint::Tenor {
                    expiry: 1.0,
                    tenor: 5.0
                },
                VolBoundary::Strict
            )
            .is_err()
    );
    let black = source
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.02,
                output: VolQuoteType::BlackLognormal,
            },
            VolBoundary::Strict,
        )
        .expect("Black quote")
        .sigma;
    let normal = source
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.02,
                output: VolQuoteType::Normal,
            },
            VolBoundary::Strict,
        )
        .expect("normal quote")
        .sigma;
    assert!((black - 0.4056666666666667).abs() < 1e-12);
    assert!((normal - 0.008060000000000001).abs() < 1e-12);
}

#[test]
fn b2_clamped_cube_preserves_small_valid_quote() {
    use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
    use finstack_quant_models::volatility::{get_cube_vol, get_cube_vol_clamped};
    let p = SabrParameterData::new(0.0001, 1.0, 0.3, 0.0, None).expect("params");
    let cube = VolCube::from_grid("LOW", &[1.0], &[5.0], &[p], &[0.02]).expect("cube");
    let checked = get_cube_vol(&cube, 1.0, 5.0, 0.02, VolQuoteType::BlackLognormal).expect("quote");
    let clamped =
        get_cube_vol_clamped(&cube, 1.0, 5.0, 0.02, VolQuoteType::BlackLognormal).unwrap();
    assert!((checked - 0.00010075000000000001).abs() < 1e-14);
    assert!(
        (checked - clamped).abs() < 1e-14,
        "checked {checked}, clamped {clamped}"
    );
}

#[test]
fn b2_clamped_cube_never_fabricates_volatility_for_invalid_black_rates() {
    use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
    use finstack_quant_models::volatility::get_cube_vol_clamped;
    let p = SabrParameterData::new(0.008, 0.5, 0.3, 0.0, None).expect("params");
    let cube = VolCube::from_grid("INVALID", &[1.0], &[5.0], &[p], &[-0.01]).expect("cube");
    assert!(get_cube_vol_clamped(&cube, 1.0, 5.0, -0.01, VolQuoteType::BlackLognormal).is_err());
}

#[test]
fn b4_normal_cube_rejects_signed_rates_with_fractional_beta() {
    use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
    let p = SabrParameterData::new(0.008, 0.00005, 0.3, -0.2, None).expect("params");
    let cube = VolCube::from_grid("SMALL-BETA", &[1.0], &[5.0], &[p], &[-0.01]).expect("cube");
    let source = VolSource::Cube(Arc::new(cube));
    assert!(
        source
            .quote(
                VolPoint::Tenor {
                    expiry: 1.0,
                    tenor: 5.0
                },
                VolBoundary::Strict
            )
            .is_err()
    );
    assert!(
        source
            .quote(
                VolPoint::Cube {
                    expiry: 1.0,
                    tenor: 5.0,
                    strike: 0.001,
                    output: VolQuoteType::Normal
                },
                VolBoundary::Flat
            )
            .is_err()
    );
}

fn hw_option_curve() -> finstack_quant_core::market_data::term_structures::DiscountCurve {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    DiscountCurve::builder("HW-OPTION")
        .base_date(Date::from_calendar_date(2025, time::Month::January, 1).expect("date"))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (10.0, 0.6703200460356393)])
        .build()
        .expect("curve")
}

#[test]
fn hw_bond_option_rejects_negative_smoothed_aggregate() {
    use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
    use finstack_quant_models::types::OptionType;

    let curve = hw_option_curve();
    let tree =
        HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.0, 0.02, 8), &curve, 1.0, &[1.0])
            .expect("Ho-Lee limit");
    // Independent 60-digit Ho-Lee worksheet. Strike bisects the two highest
    // affine bond values, 1.255982781361950 and 1.195935308269255. Only the
    // all-down path pays. Normalizing the eight independent discounted moves
    // to the 4% curve gives its state price 5.970503607026625e-7.
    let strike = 1.2259590448156024;
    let plain = tree
        .bond_option_price(5.0, strike, OptionType::Call, false, &curve)
        .expect("pointwise exercise");
    assert!((plain - 1.7925682734638493e-8).abs() < 1e-19, "{plain}");

    // Adjacent state price ratio 31.82919009688748 exceeds the midpoint
    // correction ratio 23, implying an inadmissible PV of -6.59455252e-9.
    let err = tree
        .bond_option_price(5.0, strike, OptionType::Call, true, &curve)
        .expect_err("negative aggregate must fail explicitly");
    assert!(
        matches!(&err, finstack_quant_core::Error::Computation(msg) if msg.contains("negative Hull-White bond option price")),
        "{err}"
    );
}

#[test]
fn m1_hw_bond_option_converges_to_independent_affine_price() {
    use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
    use finstack_quant_models::types::OptionType;

    let kappa: f64 = 0.07;
    let sigma: f64 = 0.02;
    let expiry: f64 = 1.0;
    let maturity: f64 = 5.0;
    let strike: f64 = 0.83;
    let curve = hw_option_curve();
    // Independent Hull-White discount-bond option formula (QuantLib's
    // HullWhite::discountBondOption), with unit bond face and expiry strike.
    let expected = 0.03399944782262645;
    let mut errors = Vec::new();
    for steps in [25, 100, 400] {
        let tree = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::new(kappa, sigma, steps),
            &curve,
            expiry,
            &[expiry],
        )
        .expect("tree");
        let actual = tree
            .bond_option_price(maturity, strike, OptionType::Call, false, &curve)
            .expect("affine exercise and lattice discount");
        errors.push((actual - expected).abs());
    }
    assert!(
        errors[2] < errors[0] && errors[2] < 2e-5,
        "convergence errors {errors:?}"
    );
}

/// A payoff kink sampled at the lattice nodes makes the pricing error ripple
/// as the strike moves across a node cell; that ripple is what turns
/// bump-and-reprice sensitivities into noise. Kink smoothing must remove most
/// of it against the exact Hull-White discount-bond option price.
#[test]
fn hw_bond_option_error_does_not_ripple_with_strike_once_the_kink_is_smoothed() {
    use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
    use finstack_quant_models::types::OptionType;

    let kappa: f64 = 0.07;
    let sigma: f64 = 0.02;
    let expiry: f64 = 1.0;
    let maturity: f64 = 5.0;
    let curve = hw_option_curve();
    let tree = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::new(kappa, sigma, 200),
        &curve,
        expiry,
        &[expiry],
    )
    .expect("tree");
    for smooth in [false, true] {
        assert!(
            tree.bond_option_price(0.5, 0.83, OptionType::Call, smooth, &curve)
                .is_err()
        );
        assert!(
            tree.bond_option_price(maturity, f64::NAN, OptionType::Call, smooth, &curve)
                .is_err()
        );
        // A bond maturing exactly at exercise pays one. A put struck at
        // 1.25 delivers 0.25 after one year, discounted at continuous 4%.
        let put = tree
            .bond_option_price(expiry, 1.25, OptionType::Put, smooth, &curve)
            .unwrap();
        assert!((put - 0.2401973597880808).abs() < 1e-12);
    }
    // QuantLib 1.43 HullWhite.discountBondOption on a flat 4% curve.
    // 61 strikes span roughly ten exercise cells.
    let mut plain_errors = Vec::new();
    let mut smoothed_errors = Vec::new();
    for (strike, exact) in [
        (0.8300, 0.03399944782262645),
        (0.8305, 0.03369307547019227),
        (0.8310, 0.03338831434465875),
        (0.8315, 0.033085168423462596),
        (0.8320, 0.03278364156248001),
        (0.8325, 0.032483737495346166),
        (0.8330, 0.03218545983280377),
        (0.8335, 0.03188881206208137),
        (0.8340, 0.03159379754630059),
        (0.8345, 0.03130041952391358),
        (0.8350, 0.031008681108170916),
        (0.8355, 0.030718585286617906),
        (0.8360, 0.030430134920622895),
        (0.8365, 0.030143332744934064),
        (0.8370, 0.02985818136726795),
        (0.8375, 0.029574683267927157),
        (0.8380, 0.029292840799449528),
        (0.8385, 0.02901265618628674),
        (0.8390, 0.028734131524514102),
        (0.8395, 0.028457268781570923),
        (0.8400, 0.0281820697960308),
        (0.8405, 0.0279085362774027),
        (0.8410, 0.027636669805963632),
        (0.8415, 0.027366471832619352),
        (0.8420, 0.02709794367879848),
        (0.8425, 0.026831086536374192),
        (0.8430, 0.026565901467618825),
        (0.8435, 0.026302389405186855),
        (0.8440, 0.026040551152128916),
        (0.8445, 0.025780387381935905),
        (0.8450, 0.025521898638612664),
        (0.8455, 0.02526508533678222),
        (0.8460, 0.025009947761819088),
        (0.8465, 0.02475648607001223),
        (0.8470, 0.024504700288758337),
        (0.8475, 0.024254590316783117),
        (0.8480, 0.024006155924392498),
        (0.8485, 0.023759396753753242),
        (0.8490, 0.023514312319200568),
        (0.8495, 0.023270902007576443),
        (0.8500, 0.02302916507859449),
        (0.8505, 0.022789100665234225),
        (0.8510, 0.02255070777416268),
        (0.8515, 0.022313985286182704),
        (0.8520, 0.022078931956711057),
        (0.8525, 0.02184554641628086),
        (0.8530, 0.02161382717107308),
        (0.8535, 0.021383772603473003),
        (0.8540, 0.02115538097265454),
        (0.8545, 0.020928650415188557),
        (0.8550, 0.020703578945679205),
        (0.8555, 0.020480164457423535),
        (0.8560, 0.020258404723097576),
        (0.8565, 0.020038297395466413),
        (0.8570, 0.01981984000811913),
        (0.8575, 0.01960302997622708),
        (0.8580, 0.01938786459732697),
        (0.8585, 0.019174341052126037),
        (0.8590, 0.018962456405331365),
        (0.8595, 0.018752207606500763),
        (0.8600, 0.018543591490916923),
    ] {
        let plain = tree
            .bond_option_price(maturity, strike, OptionType::Call, false, &curve)
            .unwrap();
        let smoothed = tree
            .bond_option_price(maturity, strike, OptionType::Call, true, &curve)
            .unwrap();
        plain_errors.push(plain - exact);
        smoothed_errors.push(smoothed - exact);
    }
    let spread = |errors: &[f64]| {
        errors.iter().copied().fold(f64::MIN, f64::max)
            - errors.iter().copied().fold(f64::MAX, f64::min)
    };
    let (plain, smoothed) = (spread(&plain_errors), spread(&smoothed_errors));
    assert!(
        smoothed < 0.25 * plain,
        "kink smoothing left the strike ripple at {smoothed:e} against {plain:e} unsmoothed"
    );
    // The correction is zero-mean over the crossing position, so it must not
    // move the price level: a plain cell average would lift the mean error by
    // about a third of the unsmoothed ripple.
    let mean = |errors: &[f64]| {
        finstack_quant_core::math::stats::mean(errors)
            .unwrap()
            .unwrap()
    };
    let shift = (mean(&smoothed_errors) - mean(&plain_errors)).abs();
    assert!(
        shift < 0.1 * plain,
        "kink smoothing moved the mean pricing error by {shift:e} against a ripple of {plain:e}"
    );
}
