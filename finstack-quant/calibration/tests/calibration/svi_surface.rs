//! Integration tests for SVI volatility-surface calibration (canonical engine).
//!
//! ## What these tests guard
//!
//! ### Task-18 bug (M11): cross-expiry interpolation calendar safety
//!
//! `interpolate_svi_vol` interpolates total variance `w` between two
//! calibrated SVI expiry slices. The pre-fix code evaluated *both* slices at
//! a single log-moneyness `k` computed once from the **target** expiry's
//! forward (`k = ln(K / F(T_target))`).
//!
//! Each SVI slice, however, is calibrated in *its own* forward-moneyness
//! coordinate `k_i = ln(K / F(T_i))`. With a non-flat discount curve
//! `F(T_1) != F(T_2) != F(T_target)`, so evaluating both slices at the
//! target's `k` compares total variances at *different absolute strikes* —
//! which can make the interpolated `w` **decrease** in `T` at a fixed
//! absolute strike, a calendar-spread arbitrage.
//!
//! The fix recomputes `k_i` per slice before evaluating its total variance.
//!
//! `svi_surface_grid_is_calendar_monotone_under_nonflat_curve` calibrates a
//! genuine 3-expiry SVI surface against a steep (non-flat) discount curve and
//! asserts the produced grid is calendar-monotone at every strike. The
//! `target_expiries` straddle the calibrated knots, so the grid nodes store
//! `interpolate_svi_vol` outputs directly — reading them back exercises the
//! cross-expiry interpolation, not surface bilinear interpolation.

use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, FittedExpiryExtrapolation, StepParams,
    SviSurfaceParams, VolSurfaceParams,
};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::QuoteId;
use finstack_quant_calibration::quotes::VolQuote;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::UnderlyingId;

use time::Month;

use crate::cal_utils;

const UNDERLYING: &str = "SPX";
const DISCOUNT_ID: &str = "USD-OIS";

/// Continuously-compounded zero rate of the test discount curve.
///
/// Deliberately steep and rising so the forward `F(T) = SPOT * exp(r(T)*T)`
/// is genuinely T-dependent — that non-flatness is what makes the per-slice
/// forward-moneyness recomputation matter.
// Continuous zero .01+.09t tabulated on ACT/365F discount and quote dates.
fn nonflat_discount_curve(base_date: Date) -> DiscountCurve {
    let knots = [
        (0.0, 1.0),
        (0.5013698630136987, 0.9727412568931132),
        (0.9, 0.9213640904987316),
        (1.0, 0.9048374180359595),
        (1.5013698630136987, 0.8042189423401577),
        (2.2, 0.6328005458083922),
        (3.0, 0.4317105234290797),
        (4.0, 0.2276376883838127),
    ];
    DiscountCurve::builder(DISCOUNT_ID)
        .base_date(base_date)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("non-flat discount curve")
}

// Dated SVI sheet. At K/F = .70,.82,.92,1,1.10,1.22,1.40,
// w = a+b[rho*(log(K/F)-m)+hypot(log(K/F)-m,sigma)], vol=sqrt(w/T).
// Parameters and held-out controls are checked separately below.
fn svi_option_quotes() -> Vec<MarketQuote> {
    let mut quotes = Vec::new();
    for (expiry_date, row) in [
        (
            time::macros::date!(2025 - 07 - 04),
            [
                (71.96158228507392, 0.3932727862824986),
                (84.29785353394374, 0.3599743256905297),
                (94.57807957466859, 0.34086839750528347),
                (102.80226040724847, 0.33387433141492534),
                (113.08248644797332, 0.33805032347362307),
                (125.41875769684313, 0.35943385744108913),
                (143.92316457014783, 0.4050546059479437),
            ],
        ),
        (
            time::macros::date!(2026 - 07 - 04),
            [
                (87.04097393715993, 0.2906813332995939),
                (101.96228375495879, 0.27612010908030277),
                (114.3967086031245, 0.2693637671198264),
                (124.34424848165706, 0.26869221320572767),
                (136.77867332982277, 0.2741333014899349),
                (151.69998314762162, 0.28703688911630126),
                (174.08194787431987, 0.31032644691640104),
            ],
        ),
        (
            time::macros::date!(2028 - 01 - 02),
            [
                (162.1456883746764, 0.2862723973366423),
                (189.94209209604952, 0.27936919439390506),
                (213.10576186386047, 0.2772177648074103),
                (231.6366976781092, 0.2783882181415011),
                (254.80036744592013, 0.2830457240577243),
                (282.5967711672932, 0.2912307947236109),
                (324.2913767493528, 0.30464242837199085),
            ],
        ),
    ] {
        for (strike, vol) in row {
            quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("{UNDERLYING}-VOL-{expiry_date}-{strike}")),
                underlying: UnderlyingId::new(UNDERLYING),
                expiry: expiry_date,
                strike,
                vol,
            }));
        }
    }
    quotes
}

#[test]
fn svi_surface_grid_is_calendar_monotone_under_nonflat_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).expect("base_date");

    // Sanity-check the fixture: the discount curve is genuinely non-flat, so
    // forwards differ materially across the calibrated expiries.
    let discount = nonflat_discount_curve(base_date);
    let source_market = cal_utils::spx_market()
        .insert(discount)
        .expect("insert market curve");
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);

    let quotes = svi_option_quotes();
    cal_utils::extend_market_data(&mut market_data, &quotes);

    // Target expiry grid STRADDLES the calibrated knots (0.5, 1.5, 3.0) so the
    // surface stores genuine cross-expiry interpolation results at 0.9 and 2.2.
    let target_expiries = vec![0.5013698630136987, 0.9, 1.5013698630136987, 2.2, 3.0];
    let target_strikes = vec![
        71.96158228507392,
        80.0,
        84.29785353394374,
        87.04097393715993,
        94.57807957466859,
        95.0,
        101.96228375495879,
        102.80226040724847,
        103.0,
        113.08248644797332,
        114.3967086031245,
        115.0,
        124.34424848165706,
        125.41875769684313,
        135.0,
        136.77867332982277,
        143.92316457014783,
        151.69998314762162,
        162.1456883746764,
        174.08194787431987,
        189.94209209604952,
        213.10576186386047,
        231.6366976781092,
        254.80036744592013,
        282.5967711672932,
        324.2913767493528,
    ];
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("svi_quotes".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "svi_surface_plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: CalibrationConfig::default(),
        steps: vec![CalibrationStep {
            id: "svi_step".to_string(),
            quote_set: "svi_quotes".to_string(),
            params: StepParams::SviSurface(SviSurfaceParams {
                expiry_extrapolation: FittedExpiryExtrapolation::Error,
                slice_vol_tolerance: 0.005,
                fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                    seed: finstack_quant_models::volatility::svi::SviParams::new(
                        0.04, 0.1, 0., 0., 0.1,
                    )
                    .expect("interior seed"),
                    residual_tolerance: 1e-12,
                    step_tolerance: 1e-12,
                    max_iterations: 300,
                    density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                    density_tolerance: 1e-10,
                },
                vol_surface_id: "SPX-SVI".to_string(),
                base_date,
                underlying_ticker: UNDERLYING.to_string(),
                discount_curve_id: Some(DISCOUNT_ID.into()),
                target_expiries: target_expiries.clone(),
                target_strikes: target_strikes.clone(),
                spot_override: None,
                dividend_yield_override: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,
        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("SVI surface calibration must not error");
    let report = result
        .result
        .step_reports
        .get("svi_step")
        .expect("step report for 'svi_step' must be present");
    assert!(
        report.success,
        "SVI surface calibration must converge; report: {report:?}"
    );
    assert!(
        report.iterations > 3,
        "iteration count must report solver work rather than expiry slice count"
    );

    // The per-expiry SVI parameters behind the gridded surface are exported
    // on the report: one slice per quoted expiry, accounting for every solver
    // iteration, each reproducing the smile its quotes were generated from.
    let slices = &report.fitted_slices;
    assert_eq!(slices.len(), 3);
    assert_eq!(
        slices.iter().map(|slice| slice.iterations).sum::<usize>(),
        report.iterations
    );
    for (slice, (expiry, a, b, rho, m, sigma, atm)) in slices.iter().zip([
        (
            0.5013698630136987,
            0.02,
            0.15,
            0.3,
            0.1,
            0.25,
            0.33387433141492534,
        ),
        (
            1.5013698630136987,
            0.07,
            0.16,
            0.3,
            0.05,
            0.25,
            0.26869221320572767,
        ),
        (3.0, 0.19, 0.17, 0.3, 0.0, 0.25, 0.2783882181415011),
    ]) {
        assert!((slice.expiry - expiry).abs() < 1e-12);
        assert!(slice.max_abs_quote_error.is_finite());
        let finstack_quant_calibration::FittedSliceParameters::Svi(fitted) = &slice.parameters
        else {
            panic!("expected SVI")
        };
        let fitted = &fitted.parameters;
        for (value, expected) in [
            (fitted.a(), a),
            (fitted.b(), b),
            (fitted.rho(), rho),
            (fitted.m(), m),
            (fitted.sigma(), sigma),
        ] {
            assert!((value - expected).abs() < 1e-3, "{value} vs {expected}");
        }
        let vol = fitted.implied_vol(0., slice.expiry).expect("ATM");
        assert!((vol - atm).abs() < 1e-3);
    }
    let context =
        MarketContext::try_from(result.result.final_market).expect("restore market context");
    let surface = context
        .get_surface("SPX-SVI")
        .expect("calibrated SVI surface must be present");

    // Calendar-spread no-arbitrage: total variance w = vol^2 * T must be
    // non-decreasing in T at every fixed absolute strike. With the pre-fix
    // single-k interpolation this is violated off-ATM (e.g. at strike 135).
    // Per-date rows of annualized vols in ascending strike order, including
    // both unquoted tenors. The worksheet interpolates total variance.
    let rows: Vec<Vec<f64>> =
        serde_json::from_str(include_str!("../fixtures/svi_surface.json")).unwrap();
    assert_eq!(rows.len(), target_expiries.len());
    for (row, t) in rows.iter().zip(target_expiries) {
        let (&expiry, controls) = row.split_first().unwrap();
        assert_eq!(t, expiry);
        assert_eq!(controls.len(), target_strikes.len());
        for (&strike, &expected) in target_strikes.iter().zip(controls) {
            let vol = finstack_quant_models::volatility::get_surface_vol(&surface, t, strike)
                .expect("grid vol");
            assert!(
                (vol - expected).abs() < 1e-6,
                "{t} {strike}: {vol} vs {expected}"
            );
        }
    }
}

#[test]
fn calibrated_surfaces_preserve_total_variance_between_published_expiries() {
    let base_date = Date::from_calendar_date(2025, Month::January, 3).expect("base date");
    let expiries = vec![0.4986301369863014, 1.0];
    let strikes = vec![80.0, 90.0, 100.0, 110.0, 120.0];
    let discount = DiscountCurve::builder(DISCOUNT_ID)
        .base_date(base_date)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("zero-rate discount curve");
    let source_market = cal_utils::spx_market()
        .insert(discount)
        .expect("insert market curve");
    let mut quotes = Vec::new();
    // Flat total variances .04 and .0401, ACT/365F.
    for (days, expiry, vol) in [
        (182, time::macros::date!(2025 - 07 - 04), 0.2832309662091704),
        (
            365,
            time::macros::date!(2026 - 01 - 03),
            0.20024984394500786,
        ),
    ] {
        for &strike in &strikes {
            quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("flat-{days}-{strike}")),
                underlying: UNDERLYING.into(),
                expiry,
                strike,
                vol,
            }));
        }
    }
    let (prior_market, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let steps = [
        StepParams::VolSurface(VolSurfaceParams {
            sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
            vol_surface_id: "FLAT-VOL".into(),
            base_date,
            underlying_ticker: UNDERLYING.into(),
            discount_curve_id: Some(DISCOUNT_ID.into()),
            beta: 1.0,
            target_expiries: expiries.clone(),
            target_strikes: strikes.clone(),
            spot_override: None,
            dividend_yield_override: None,
            expiry_extrapolation: FittedExpiryExtrapolation::Error,
        }),
        StepParams::SviSurface(SviSurfaceParams {
            expiry_extrapolation: FittedExpiryExtrapolation::Error,
            slice_vol_tolerance: 0.005,
            fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                seed: finstack_quant_models::volatility::svi::SviParams::new(
                    0.04, 0.1, 0., 0., 0.1,
                )
                .expect("interior seed"),
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 300,
                density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                density_tolerance: 1e-10,
            },
            vol_surface_id: "FLAT-VOL".into(),
            base_date,
            underlying_ticker: UNDERLYING.into(),
            discount_curve_id: Some(DISCOUNT_ID.into()),
            target_expiries: expiries,
            target_strikes: strikes.clone(),
            spot_override: None,
            dividend_yield_override: None,
        }),
    ];
    for params in steps {
        let envelope = CalibrationEnvelope {
            schema_url: None,
            schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
            plan: CalibrationPlan {
                id: "delivered-total-variance".into(),
                description: None,
                quote_sets: [("flat".into(), cal_utils::quote_set_ids(&quotes))].into(),
                settings: CalibrationConfig::default(),
                steps: vec![CalibrationStep {
                    id: "surface".into(),
                    quote_set: "flat".into(),
                    params,
                }],
            },
            market_data: market_data.clone(),
            prior_market: prior_market.clone(),
        };
        let result = engine::calibrate(&envelope).expect("flat-smile calibration");
        assert!(result.result.report.success, "{:?}", result.result.report);
        let context = MarketContext::try_from(result.result.final_market).expect("restore context");
        let surface = context.get_surface("FLAT-VOL").expect("delivered surface");
        // Linear total variance between .04 and .0401 on 40 equal intervals.
        let controls: Vec<[f64; 2]> =
            serde_json::from_str(include_str!("../fixtures/flat_calendar.json")).unwrap();
        assert_eq!(controls.len(), 41);
        for [expiry, expected] in controls {
            for &strike in &strikes {
                let vol =
                    finstack_quant_models::volatility::get_surface_vol(&surface, expiry, strike)
                        .expect("surface");
                assert!(
                    (vol - expected).abs() < 1e-6,
                    "{expiry} {strike}: {vol} vs {expected}"
                );
            }
        }
    }
}

/// Execute real surface solves across the fit/acceptance/execution-policy matrix.
#[test]
fn surface_acceptance_policy_preserves_fit_and_execution_controls() {
    use finstack_quant_calibration::validation::ValidationMode;
    let base_date = Date::from_calendar_date(2025, Month::January, 3).expect("base date");
    let strikes = vec![70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 140.0];
    let discount = DiscountCurve::flat(
        DISCOUNT_ID,
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("3% discount");
    let source_market = cal_utils::spx_market()
        .insert(discount)
        .expect("insert market curve");
    // QuantLib sabrVolatility, 3% continuous forward carry, alpha=.2,
    // beta=1, nu=1, rho=-.3. Two rows exercise calendar validation.
    // Sparse publication omits material curvature in both wings.
    let mut quotes = Vec::new();
    for (expiry, row) in [
        (
            time::macros::date!(2026 - 01 - 03),
            [
                0.3200670268250929,
                0.27840687369457584,
                0.24305634483903008,
                0.21681792663303187,
                0.20464954574092456,
                0.20742027270303354,
                0.23424902776146786,
            ],
        ),
        (
            time::macros::date!(2027 - 01 - 03),
            [
                0.3471933344227777,
                0.30327093186936877,
                0.26533335244531103,
                0.23539694372451103,
                0.21799633169942673,
                0.21611299422919364,
                0.2400985692826295,
            ],
        ),
    ] {
        for (&strike, vol) in strikes.iter().zip(row) {
            quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("matrix-{expiry}-{strike}")),
                underlying: UNDERLYING.into(),
                expiry,
                strike,
                vol,
            }));
        }
    }
    let (prior_market, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let steps = [
        StepParams::VolSurface(VolSurfaceParams {
            sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
            vol_surface_id: "MATRIX".into(),
            base_date,
            underlying_ticker: UNDERLYING.into(),
            discount_curve_id: Some(DISCOUNT_ID.into()),
            beta: 1.0,
            target_expiries: vec![1.0, 2.0],
            target_strikes: strikes.clone(),
            spot_override: None,
            dividend_yield_override: None,
            expiry_extrapolation: FittedExpiryExtrapolation::Error,
        }),
        StepParams::SviSurface(SviSurfaceParams {
            expiry_extrapolation: FittedExpiryExtrapolation::Error,
            slice_vol_tolerance: 0.005,
            fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                seed: finstack_quant_models::volatility::svi::SviParams::new(
                    0.04, 0.1, 0., 0., 0.1,
                )
                .expect("interior seed"),
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 300,
                density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                density_tolerance: 1e-10,
            },
            vol_surface_id: "MATRIX".into(),
            base_date,
            underlying_ticker: UNDERLYING.into(),
            discount_curve_id: Some(DISCOUNT_ID.into()),
            target_expiries: vec![1.0, 2.0],
            target_strikes: strikes,
            spot_override: None,
            dividend_yield_override: None,
        }),
    ];
    // Each row gives the policy and expected diagnostic outcome for
    // dense and sparse publication. The 10% cap is a deliberate validation
    // failure. The ordinary arbitrage and 0.001 quote gates remain active.
    use ValidationMode::{Error, Warn};
    for params in steps {
        let mut sparse = params.clone();
        match &mut sparse {
            StepParams::VolSurface(p) => p.target_strikes = vec![70., 100., 140.],
            StepParams::SviSurface(p) => p.target_strikes = vec![70., 90., 100., 120., 140.],
            _ => unreachable!(),
        }
        for (panel, mode, limit, strict_rejects, success, valid, warning, fit) in [
            (&params, Warn, 5., false, true, true, false, true),
            (&params, Error, 5., false, true, true, false, true),
            (&params, Warn, 0.1, false, true, true, true, true),
            (&params, Error, 0.1, true, false, false, false, true),
            (&sparse, Warn, 5., true, false, true, false, false),
            (&sparse, Error, 5., true, false, true, false, false),
            (&sparse, Warn, 0.1, true, false, true, true, false),
            (&sparse, Error, 0.1, true, false, false, false, false),
        ] {
            for (fail_on_bad_fit, rejects) in [(true, strict_rejects), (false, false)] {
                let mut settings = CalibrationConfig {
                    validation_mode: mode.clone(),
                    fail_on_bad_fit,
                    ..Default::default()
                };
                settings.validation.max_volatility = limit;
                let envelope = CalibrationEnvelope {
                    schema_url: None,
                    schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
                    plan: CalibrationPlan {
                        id: "surface-policy".into(),
                        description: None,
                        quote_sets: [("quotes".into(), cal_utils::quote_set_ids(&quotes))].into(),
                        settings,
                        steps: vec![CalibrationStep {
                            id: "surface".into(),
                            quote_set: "quotes".into(),
                            params: panel.clone(),
                        }],
                    },
                    market_data: market_data.clone(),
                    prior_market: prior_market.clone(),
                };
                let execution = engine::calibrate(&envelope);
                if rejects {
                    assert!(execution.is_err(), "{panel:?} {mode:?} {limit}");
                    continue;
                }
                let result = execution.expect("policy execution");
                let report = &result.result.step_reports["surface"];
                assert_eq!(report.success, success, "{report:?}");
                assert_eq!(report.validation_passed, valid, "{report:?}");
                assert_eq!(
                    report.metadata.contains_key("validation_warning"),
                    warning,
                    "{report:?}"
                );
                assert_eq!(report.max_residual <= 0.001, fit, "{report:?}");
                if !valid {
                    assert!(
                        report
                            .validation_error
                            .as_deref()
                            .is_some_and(|s| s.contains("volatility"))
                    );
                }
            }
        }
    }
}

#[test]
fn negative_fitted_svi_density_cannot_be_waived_by_surface_policy() {
    use finstack_quant_calibration::validation::ValidationMode;
    let base_date = Date::from_calendar_date(2025, Month::January, 3).expect("base date");
    // SVI a=.015 (year 1), .025 (year 2), b=.5, rho=.6, m=.2,
    // sigma=.1. Independent analytic Durrleman g(.5)=-0.45830907
    // in year one, at the right boundary of the quote panel.
    let strikes = vec![
        60.653065971263345,
        74.08182206817179,
        90.48374180359595,
        100.0,
        110.51709180756477,
        122.14027581601698,
        134.9858807576003,
        164.87212707001282,
    ];
    let mut quotes = Vec::new();
    for (years, expiry, row) in [
        (
            1,
            time::macros::date!(2026 - 01 - 03),
            [
                0.39818763239617794,
                0.3463393937738519,
                0.28829478491366956,
                0.2584635349038419,
                0.23603109566041242,
                0.25495097567963926,
                0.34016272299982364,
                0.5129462769222709,
            ],
        ),
        (
            2,
            time::macros::date!(2027 - 01 - 03),
            [
                0.2903044872140919,
                0.2549028988454616,
                0.21577057608536318,
                0.19596351557750424,
                0.18126041779530183,
                0.19364916731037085,
                0.25070967085321494,
                0.3695361166438397,
            ],
        ),
    ] {
        for (&strike, vol) in strikes.iter().zip(row) {
            quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("density-{years}y-{strike}")),
                underlying: UNDERLYING.into(),
                expiry,
                strike,
                vol,
            }));
        }
    }
    let discount = DiscountCurve::builder(DISCOUNT_ID)
        .base_date(base_date)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let (prior_market, mut market_data) = cal_utils::split_market_context(
        &cal_utils::spx_market()
            .insert(discount)
            .expect("insert market curve"),
    );
    cal_utils::extend_market_data(&mut market_data, &quotes);
    for (check_arbitrage, mode) in [
        (true, ValidationMode::Warn),
        (true, ValidationMode::Error),
        (false, ValidationMode::Warn),
        (false, ValidationMode::Error),
    ] {
        let mut settings = CalibrationConfig {
            validation_mode: mode,
            fail_on_bad_fit: false,
            ..Default::default()
        };
        settings.validation.check_arbitrage = check_arbitrage;
        let envelope = CalibrationEnvelope {
            schema_url: None,
            schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
            plan: CalibrationPlan {
                id: "density-policy".into(),
                description: None,
                quote_sets: [("quotes".into(), cal_utils::quote_set_ids(&quotes))].into(),
                settings,
                steps: vec![CalibrationStep {
                    id: "surface".into(),
                    quote_set: "quotes".into(),
                    params: StepParams::SviSurface(SviSurfaceParams {
                        expiry_extrapolation: FittedExpiryExtrapolation::Error,
                        slice_vol_tolerance: 0.005,
                        fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                            seed: finstack_quant_models::volatility::svi::SviParams::new(
                                0.04, 0.1, 0., 0., 0.1,
                            )
                            .expect("interior seed"),
                            residual_tolerance: 1e-12,
                            step_tolerance: 1e-12,
                            max_iterations: 300,
                            density_points: vec![
                                -2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.,
                            ],
                            density_tolerance: 1e-10,
                        },
                        vol_surface_id: "DENSITY".into(),
                        base_date,
                        underlying_ticker: UNDERLYING.into(),
                        discount_curve_id: Some(DISCOUNT_ID.into()),
                        target_expiries: vec![1.0, 2.0],
                        target_strikes: strikes.clone(),
                        spot_override: None,
                        dividend_yield_override: None,
                    }),
                }],
            },
            market_data: market_data.clone(),
            prior_market: prior_market.clone(),
        };
        let error = engine::calibrate(&envelope)
            .expect_err("a fitted slice with sampled negative density must not be published");
        assert!(
            error.to_string().contains("sampled negative density"),
            "{error}"
        );
    }
}
