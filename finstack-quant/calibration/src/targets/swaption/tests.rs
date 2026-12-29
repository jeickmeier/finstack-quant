use super::target::*;
use crate::api::schema::{SurfaceExtrapolationPolicy, SwaptionVolConvention, SwaptionVolParams};
use crate::config::CalibrationConfig;
use crate::quotes::{MarketQuote, QuoteId, VolQuote};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::volatility::sabr::SabrParameters;
use finstack_quant_valuations_core::market::conventions::ids::SwaptionConventionId;

use std::collections::BTreeMap;
use time::Month;

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

#[test]
fn published_cube_fit_rejects_discarded_interior_smile() {
    let base = date(2025, Month::January, 1);
    let expiry = date(2026, Month::January, 1);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.40656965974059917)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let context = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let mut p = params(base);
    p.vol_convention = SwaptionVolConvention::Normal;
    p.sabr_beta = 0.0;
    p.target_expiries = vec![1.0];
    p.target_tenors = vec![1.0, 5.0];
    let mut quotes = Vec::new();
    for (tenor, maturity, vol) in [
        (1, date(2027, Month::January, 5), 0.005),
        (3, date(2029, Month::January, 5), 0.04),
        (5, date(2031, Month::January, 5), 0.02),
    ] {
        for strike in [0.02, 0.025, 0.03, 0.035, 0.04] {
            quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
                id: QuoteId::new(format!("tenor-{tenor}-strike-{strike}")),
                expiry,
                maturity,
                strike,
                vol,
                quote_type: VolQuoteType::Normal,
                convention: SwaptionConventionId::new("USD"),
            }));
        }
    }
    let (cube, report) = solve(&p, &quotes, &context, &CalibrationConfig::default())
        .expect("fit returns published cube diagnostics");
    let fitted = finstack_quant_models::volatility::get_cube_vol(
        &cube,
        1.0,
        3.0,
        0.03,
        finstack_quant_models::volatility::VolatilityConvention::Normal,
    )
    .expect("interior quote is inside the output axes");
    assert!((fitted - 0.0125).abs() < 1e-7);
    assert!(!report.success);
    assert!((report.max_residual - 0.0275).abs() < 1e-7);
    assert_eq!(report.residuals.len(), quotes.len());
    // The omitted 3Y smile is midway between 50 and 200 normal bp.
    // The published 125 bp is 275 bp below the 400 bp input.
    // An exactly flat normal smile requires nu = 0. The production
    // ATM-pinned fit bounds nu below at 0.001, so apply the same 0.001
    // normal bp fitting allowance as for the cube and maximum error.
    assert_eq!(report.success_tolerance, Some(0.0015));
    for strike in ["0.02", "0.025", "0.03", "0.035", "0.04"] {
        let residual = report.residuals[&format!("tenor-3-strike-{strike}")];
        assert!((residual + 0.0275).abs() < 1e-7);
    }
    // Separately verify that reporting retains the exact signed worst quote.
    let worst = report.worst_quote_id.as_ref().expect("worst quote");
    assert!(worst.starts_with("tenor-3-strike-"));
    assert_eq!(report.worst_quote_residual, Some(report.residuals[worst]));
    assert_eq!(report.max_residual, report.residuals[worst].abs());
}

#[test]
fn swaption_quote_currency_must_match_step_currency() {
    let p = params(date(2025, Month::January, 1));
    let quotes = [MarketQuote::Vol(VolQuote::SwaptionVol {
        id: QuoteId::new("eur-quote"),
        expiry: date(2026, Month::January, 1),
        maturity: date(2031, Month::January, 5),
        strike: 0.03,
        vol: 0.20,
        quote_type: VolQuoteType::BlackLognormal,
        convention: SwaptionConventionId::new("EUR"),
    })];
    let error = solve(
        &p,
        &quotes,
        &MarketContext::new(),
        &CalibrationConfig::default(),
    )
    .expect_err("EUR quotes cannot use a USD step's curve roles");
    assert!(
        error
            .to_string()
            .contains("currency EUR conflicts with step currency USD")
    );
}

fn params(base_date: Date) -> SwaptionVolParams {
    SwaptionVolParams {
        vol_surface_id: "USD-SWPTN".to_string(),
        base_date,
        discount_curve_id: CurveId::from("USD-OIS"),
        forward_id: None,
        currency: Currency::USD,
        vol_convention: SwaptionVolConvention::Lognormal,
        sabr_beta: 0.5,
        target_expiries: vec![1.0, 2.0],
        target_tenors: vec![5.0, 10.0],
        calendar_id: None,
        fixed_day_count: Some(DayCount::Act365F),
        swap_index: Some("USD-SOFR-3M".into()),
        vol_tolerance: None,
        sabr_extrapolation: SurfaceExtrapolationPolicy::Error,
        allow_sabr_missing_bucket_fallback: false,
    }
}

#[test]
fn date_offset_rejects_invalid_swaption_horizon() {
    let params = params(Date::MAX);
    let conventions = default_leg_conventions(&params).expect("leg conventions");
    for expiry_years in [1.0, f64::NAN, f64::INFINITY, f64::MAX] {
        assert!(
            calculate_forward_swap_rate_years(
                &params,
                expiry_years,
                5.0,
                &conventions,
                &MarketContext::new(),
            )
            .is_err()
        );
    }
}

// Jan 2 2025 expiry, T+2 USD settlement Jan 6, Jan 6 2030 maturity.
// USD-Annual quote, ACT/365F fixed vs annual SOFR, NYSE rolls, T+2
// payments. Discount factors 0.2^(t/30).
// Normal row from beta-zero Hagan z/x(z), alpha=.005, nu=.6, rho=-.2.
const EXPIRY: f64 = 1.0027397260273974;
const FORWARD: f64 = 0.055114667869424656;
const NORMAL: [(f64, f64); 5] = [
    (0.045114667869424654, 0.006481314430392279),
    (0.05011466786942466, 0.005683543279644616),
    (0.055114667869424656, 0.0051413863013698635),
    (0.060114667869424654, 0.005137830197873415),
    (0.06511466786942466, 0.005615869788898464),
];
// 80-digit Decimal exact CEV distance and Hagan midpoint correction
// (MODELS-ANALYTIC-13), alpha=.02, beta=.5, nu=.3, rho=-.2, T=366/365.
const BLACK: [(f64, f64); 5] = [
    (0.045114667869424654, 0.10111986528569039),
    (0.05011466786942466, 0.09199512896549122),
    (0.055114667869424656, 0.0857456488989289),
    (0.060114667869424654, 0.0826289171008977),
    (0.06511466786942466, 0.08226160660173094),
];
// QuantLib shifted SABR quotes at the same coordinates and parameters, with shift 2%.
const SHIFTED: [(f64, f64); 5] = [
    (0.045114667869424654, 0.08355013026620242),
    (0.05011466786942466, 0.07763658356998969),
    (0.055114667869424656, 0.0734537967686431),
    (0.060114667869424654, 0.07119270181053439),
    (0.06511466786942466, 0.07072057069720794),
];
#[test]
fn adjusted_swap_start_applies_settlement_and_business_day_conventions() {
    let base_date = date(2024, Month::January, 2);
    let p = params(base_date);
    let conventions = default_leg_conventions(&p).expect("leg conventions");
    let expiry = date(2025, Month::January, 3);

    let start = adjusted_swap_start(expiry, &conventions).expect("adjusted swap start");

    assert_eq!(start, date(2025, Month::January, 7));
}

#[test]
fn quoted_vols_are_decimal_and_must_match_the_plan_convention() {
    let normal = validate_quoted_vol(0.005, VolQuoteType::Normal, SwaptionVolConvention::Normal)
        .expect("normal");
    assert!((normal - 0.005).abs() < 1e-12);

    let lognormal = validate_quoted_vol(
        0.20,
        VolQuoteType::BlackLognormal,
        SwaptionVolConvention::Lognormal,
    )
    .expect("lognormal");
    assert!((lognormal - 0.20).abs() < 1e-12);

    let shifted_convention = SwaptionVolConvention::ShiftedLognormal { shift: 0.02 };
    assert!(
        validate_quoted_vol(
            0.20,
            VolQuoteType::ShiftedBlackLognormal,
            shifted_convention,
        )
        .is_ok()
    );
    assert!(validate_quoted_vol(0.20, VolQuoteType::BlackLognormal, shifted_convention,).is_err());
    assert!(
        validate_quoted_vol(
            0.20,
            VolQuoteType::ShiftedBlackLognormal,
            SwaptionVolConvention::Lognormal,
        )
        .is_err()
    );

    let mismatch = validate_quoted_vol(
        0.20,
        VolQuoteType::BlackLognormal,
        SwaptionVolConvention::Normal,
    )
    .expect_err("mismatched convention");
    assert!(
        mismatch
            .to_string()
            .contains("conflicts with plan convention")
    );
}

#[test]
fn calibrate_normal_decimal_quotes_preserves_atm_vol_in_model_units() {
    let base_date = date(2024, Month::January, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.20)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let mut p = params(base_date);
    p.vol_convention = SwaptionVolConvention::Normal;
    p.sabr_beta = 0.0;
    let expiry_date = time::macros::date!(2025 - 01 - 02);
    let maturity_date = time::macros::date!(2030 - 01 - 06);
    p.target_expiries = vec![EXPIRY];
    p.target_tenors = vec![5.0];
    let panel = NORMAL;
    let mut quotes = Vec::new();
    for (k, vol_dec) in panel {
        quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new(format!("USD-SWPTN-VOL-1Yx5Y-{k}")),
            expiry: expiry_date,
            maturity: maturity_date,
            strike: k,
            vol: vol_dec,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD-Annual"),
        }));
    }

    let config = CalibrationConfig::default();
    let (cube, report) = solve(&p, &quotes, &ctx, &config).expect("solve");
    assert!(
        report.iterations > 1,
        "report must retain actual LM work across deterministic starts"
    );
    assert!(
        report
            .metadata
            .get("sabr_winning_starts")
            .is_some_and(|value| value.contains("rho="))
    );
    assert!(report.metadata.contains_key("sabr_parameters_at_bounds"));

    // VolCube stores SABR params; verify calibrated alpha matches ground truth.
    // For beta=0 (normal SABR), alpha IS the ATM normal vol.
    assert!(report.success, "{report:?}");
    assert!(
        (cube.forwards()[0] - FORWARD).abs() < 1e-12,
        "{:?}",
        cube.forwards()
    );
    for (k, expected) in panel {
        let vol = finstack_quant_models::volatility::get_cube_vol(
            &cube,
            EXPIRY,
            5.,
            k,
            finstack_quant_models::volatility::VolatilityConvention::Normal,
        )
        .expect("normal");
        assert!((vol - expected).abs() < 1e-6);
    }
    let true_alpha = 0.005;
    let calibrated = cube.params_at(0, 0).expect("node (0, 0)");
    assert!((calibrated.beta()).abs() < 1e-12);
    assert!((calibrated.nu() - 0.6).abs() < 0.001);
    assert!((calibrated.rho() + 0.2).abs() < 0.001);
    assert!(
        (calibrated.alpha() - true_alpha).abs() <= 0.0005,
        "alpha mismatch: calibrated={} true={}",
        calibrated.alpha(),
        true_alpha
    );
}

#[test]
fn calibrate_lognormal_decimal_quotes_preserves_atm_vol_in_model_units() {
    calibrate_black_quotes_with_shift(None);
}

#[test]
fn calibrated_shifted_cube_materialization_preserves_quote_coordinates() {
    calibrate_black_quotes_with_shift(Some(0.02));
}

fn calibrate_black_quotes_with_shift(shift: Option<f64>) {
    let base_date = date(2024, Month::January, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.20)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let mut p = params(base_date);
    p.vol_convention = match shift {
        Some(shift) => SwaptionVolConvention::ShiftedLognormal { shift },
        None => SwaptionVolConvention::Lognormal,
    };
    let quote_type = if shift.is_some() {
        VolQuoteType::ShiftedBlackLognormal
    } else {
        VolQuoteType::BlackLognormal
    };
    p.sabr_beta = 0.5;
    let expiry_date = time::macros::date!(2025 - 01 - 02);
    let maturity_date = time::macros::date!(2030 - 01 - 06);
    p.target_expiries = vec![EXPIRY];
    p.target_tenors = vec![5.0];
    let panel = if shift.is_some() { SHIFTED } else { BLACK };
    let mut quotes = Vec::new();
    for (k, vol_dec) in panel {
        quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new(format!("USD-SWPTN-VOL-LN-1Yx5Y-{k}")),
            expiry: expiry_date,
            maturity: maturity_date,
            strike: k,
            vol: vol_dec,
            quote_type,
            convention: SwaptionConventionId::new("USD-Annual"),
        }));
    }

    let config = CalibrationConfig {
        ..CalibrationConfig::default()
    };
    let (cube, report) = solve(&p, &quotes, &ctx, &config).expect("solve");
    assert!(report.success, "{report:?}");
    assert!((cube.forwards()[0] - FORWARD).abs() < 1e-12);
    let calibrated = cube.params_at(0, 0).expect("calibrated SABR");
    assert!((calibrated.alpha() - 0.02).abs() < 1e-5);
    assert!((calibrated.beta() - 0.5).abs() < 1e-12);
    assert!((calibrated.nu() - 0.3).abs() < 0.001);
    assert!((calibrated.rho() + 0.2).abs() < 0.001);
    for (k, expected) in panel {
        let vol = finstack_quant_models::volatility::get_cube_vol(
            &cube,
            EXPIRY,
            5.,
            k,
            finstack_quant_models::volatility::VolatilityConvention::Lognormal,
        )
        .expect("Black");
        assert!((vol - expected).abs() < 1e-6, "{k}: {vol} vs {expected}");
    }
    let strikes = panel.map(|(strike, _)| strike);
    let surface = finstack_quant_models::volatility::materialize_cube_tenor_slice(
        &cube,
        5.,
        &strikes,
        finstack_quant_models::volatility::VolatilityConvention::Lognormal,
        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
    )
    .expect("materialized cube");
    match shift {
        Some(expected) => {
            assert_eq!(surface.quote_type(), VolQuoteType::ShiftedBlackLognormal);
            assert_eq!(surface.displacements(), Some(&[expected][..]));
        }
        None => {
            assert_eq!(surface.quote_type(), VolQuoteType::BlackLognormal);
            assert_eq!(surface.displacements(), None);
        }
    }
}

/// Item 3: a failed SABR expiry/tenor bucket must fail the whole surface report.
///
/// One bucket (1Y×5Y) is given five well-behaved strikes and calibrates cleanly.
/// A second bucket (2Y×5Y) is given only two strikes — below the three-strike SABR
/// minimum — so it lands in `bucket_errors` and is `continue`d. The target grid
/// points only at the good bucket, so the `VolCube` still builds. Pre-fix the report
/// was assembled from the surviving bucket's residuals alone and reported
/// `success = true`; post-fix the non-empty `bucket_errors` must force
/// `success = false`.
#[test]
fn item3_failed_sabr_bucket_fails_surface_report() {
    let base_date = date(2024, Month::January, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.20)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // --- Good bucket: 1Y x 5Y, five strikes. ---
    let mut p = params(base_date);
    let good_expiry_date = time::macros::date!(2025 - 01 - 02);
    let good_maturity_date = time::macros::date!(2030 - 01 - 06);
    let bad_expiry_date = time::macros::date!(2026 - 01 - 02);
    let bad_maturity_date = time::macros::date!(2031 - 01 - 06);
    p.target_expiries = vec![EXPIRY, 2.0027397260273974];
    p.target_tenors = vec![5.];
    let mut quotes = Vec::new();
    for (k, vol_dec) in BLACK {
        quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new(format!("GOOD-1Yx5Y-{k}")),
            expiry: good_expiry_date,
            maturity: good_maturity_date,
            strike: k,
            vol: vol_dec,
            quote_type: VolQuoteType::BlackLognormal,
            convention: SwaptionConventionId::new("USD-Annual"),
        }));
    }

    // Three authored quotes, but only two distinct strikes for this bucket.
    for (i, k) in [0.05, 0.055, 0.05].into_iter().enumerate() {
        quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new(format!("BAD-2Yx5Y-{i}")),
            expiry: bad_expiry_date,
            maturity: bad_maturity_date,
            strike: k,
            vol: 0.20,
            quote_type: VolQuoteType::BlackLognormal,
            convention: SwaptionConventionId::new("USD-Annual"),
        }));
    }

    let config = CalibrationConfig {
        ..CalibrationConfig::default()
    };

    assert!(solve(&p, &quotes, &ctx, &config).is_err());
    // Explicit diagnostic fallback must still report a failed calibration.
    p.sabr_extrapolation = SurfaceExtrapolationPolicy::Clamp;
    p.allow_sabr_missing_bucket_fallback = true;
    let (_cube, report) = solve(&p, &quotes, &ctx, &config).expect("diagnostic cube");

    assert!(
        !report.success,
        "Item 3: a surface with a failed SABR bucket must NOT report success \
         (convergence_reason: {})",
        report.convergence_reason,
    );
    assert!(
        !report.validation_passed,
        "validation_passed must be false when a bucket failed"
    );
    assert_eq!(
        report.metadata.get("failed_buckets").map(String::as_str),
        Some("1"),
        "exactly one bucket should be recorded as failed"
    );
    assert!(
        report
            .validation_error
            .as_deref()
            .is_some_and(|e| e.contains("3 distinct strikes")),
        "validation_error should describe the failed bucket(s): {:?}",
        report.validation_error,
    );
}

#[test]
fn shifted_lognormal_uses_explicit_shift_and_does_not_auto_shift() {
    let base_date = date(2024, Month::January, 2);
    // Negative forwards via an explicit forward curve (discount curve remains standard).
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.20)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let fwd_curve = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "USD-FWD",
        base_date,
        -0.01,
        DayCount::Act365F,
    )
    .expect("forward curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let expiry_years: f64 = 1.0;
    let tenor_years: f64 = 5.0;
    let mut p = params(base_date);
    p.forward_id = Some("USD-FWD".to_string());
    p.vol_convention = SwaptionVolConvention::ShiftedLognormal { shift: 1e-6 };
    p.sabr_beta = 0.5;
    let expiry_date = time::macros::date!(2025 - 01 - 02);
    let maturity_date = time::macros::date!(2030 - 01 - 06);
    p.target_expiries = vec![EXPIRY];
    p.target_tenors = vec![5.];
    let leg = default_leg_conventions(&p).expect("leg conventions");
    let fwd = calculate_forward_swap_rate_years(&p, expiry_years, tenor_years, &leg, &ctx)
        .expect("forward");
    assert!(fwd < 0.0, "expected negative forward for test; got {}", fwd);

    let strikes = [-0.015, -0.012, -0.010, -0.008, -0.005];
    let mut quotes = Vec::new();
    for &k in &strikes {
        // Explicitly displaced Black quote; exact vol does not matter here.
        quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new(format!("USD-SWPTN-VOL-SLN-1Yx5Y-{k}")),
            expiry: expiry_date,
            maturity: maturity_date,
            strike: k,
            vol: 0.20,
            quote_type: VolQuoteType::ShiftedBlackLognormal,
            convention: SwaptionConventionId::new("USD-Annual"),
        }));
    }

    let config = CalibrationConfig::default();
    let err = solve(&p, &quotes, &ctx, &config)
        .expect_err("insufficient explicit shift should not be auto-adjusted");
    assert!(
        err.to_string().contains("Swaption SABR params missing"),
        "unexpected error: {}",
        err
    );

    // Plain Black inputs cannot acquire a hidden auto-shift merely
    // because their forwards are outside the lognormal domain.
    p.vol_convention = SwaptionVolConvention::Lognormal;
    for quote in &mut quotes {
        if let MarketQuote::Vol(VolQuote::SwaptionVol { quote_type, .. }) = quote {
            *quote_type = VolQuoteType::BlackLognormal;
        }
    }
    assert!(solve(&p, &quotes, &ctx, &config).is_err());
}

#[test]
fn forward_swap_rate_single_curve_discounts_adjusted_float_payments() {
    let base_date = date(2024, Month::January, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.20)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let p = params(base_date);
    let leg = default_leg_conventions(&p).expect("leg conventions");
    let disc = ctx.get_discount("USD-OIS").unwrap();
    let pv01 = calculate_pv01_proper(
        time::macros::date!(2025 - 01 - 06),
        time::macros::date!(2030 - 01 - 06),
        &leg,
        disc.as_ref(),
    )
    .expect("annuity");
    let actual = calculate_forward_swap_rate_years(&p, 1., 5., &leg, &ctx).expect("forward");
    assert!((pv01 - 4.099658181905262).abs() < 1e-12, "{pv01}");
    // Index-based semiannual vs quarterly SOFR-3M.
    assert!((actual - 0.05437432041005937).abs() < 1e-12, "{actual}");
}

/// Single-curve telescoping: with unadjusted float payments the float leg
/// collapses to `DF(start) - DF(end)`, so the forward times the fixed
/// annuity equals that difference of the curve's own discount factors.
#[test]
fn forward_swap_rate_single_curve_telescopes_when_float_payments_are_unadjusted() {
    let base_date = date(2024, Month::January, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.20)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let p = params(base_date);
    let mut leg = default_leg_conventions(&p).expect("leg conventions");
    leg.float_business_day_convention = BusinessDayConvention::Unadjusted;

    // One-year expiry settles T+2 on 2025-01-06; the five-year swap
    // matures 2030-01-06.
    let swap_start = time::macros::date!(2025 - 01 - 06);
    let maturity_date = time::macros::date!(2030 - 01 - 06);
    let disc_ref = ctx.get_discount("USD-OIS").expect("disc");
    let pv01 =
        calculate_pv01_proper(swap_start, maturity_date, &leg, disc_ref.as_ref()).expect("pv01");
    let df_start = disc_ref.df_on_date(swap_start).expect("start DF");
    let df_end = disc_ref.df_on_date(maturity_date).expect("end DF");
    let expected = (df_start - df_end) / pv01;

    let actual = calculate_forward_swap_rate_years(&p, 1., 5., &leg, &ctx).expect("forward");

    assert!(
        (actual - expected).abs() < 1e-12,
        "forward mismatch: actual={actual} expected={expected}"
    );
}

#[test]
fn forward_swap_rate_multi_curve_uses_df_implied_period_rates() {
    let base_date = date(2024, Month::January, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 0.75)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let forward = finstack_quant_core::market_data::term_structures::ForwardCurve::from_zero_rates(
        "USD-FWD",
        base_date,
        &[(0.0, 0.01), (1.0, 0.03), (2.0, 0.08), (3.0, 0.02)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("forward curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve");

    let mut p = params(base_date);
    p.forward_id = Some("USD-FWD".to_string());
    let leg = default_leg_conventions(&p).expect("leg conventions");
    let expiry_years = 1.0;
    let tenor_years = 1.0;
    // 4 quarterly DF-ratio coupons on log-linear zero factors, paid
    // Apr 7, Jul 7, Oct 6, Jan 6, discounted at .75^(t/5).
    let disc = ctx.get_discount("USD-OIS").expect("discount curve");
    let pv01 = calculate_pv01_proper(
        time::macros::date!(2025 - 01 - 06),
        time::macros::date!(2026 - 01 - 06),
        &leg,
        disc.as_ref(),
    )
    .expect("annuity");
    let actual = calculate_forward_swap_rate_years(&p, expiry_years, tenor_years, &leg, &ctx)
        .expect("forward");
    assert!((pv01 - 0.9035245295058041).abs() < 1e-12, "{pv01}");
    assert!((actual - 0.12988859421343768).abs() < 1e-12, "{actual}");
}

#[test]
fn sabr_param_bilinear_interpolation_interpolates_in_log_space_for_positive_params() {
    let mut grid: BTreeMap<(u64, u64), SabrParameters> = BTreeMap::new();
    let p00 = SabrParameters {
        alpha: 0.01,
        beta: 0.5,
        nu: 0.20,
        rho: -0.20,
        shift: Some(0.0),
    };
    let p10 = SabrParameters {
        alpha: 0.02,
        beta: 0.5,
        nu: 0.40,
        rho: 0.00,
        shift: Some(0.0),
    };
    let p01 = SabrParameters {
        alpha: 0.02,
        beta: 0.5,
        nu: 0.40,
        rho: -0.40,
        shift: Some(0.0),
    };
    let p11 = SabrParameters {
        alpha: 0.04,
        beta: 0.5,
        nu: 0.80,
        rho: 0.20,
        shift: Some(0.0),
    };

    grid.insert((to_basis_points(1.0), to_basis_points(5.0)), p00);
    grid.insert((to_basis_points(2.0), to_basis_points(5.0)), p10);
    grid.insert((to_basis_points(1.0), to_basis_points(10.0)), p01);
    grid.insert((to_basis_points(2.0), to_basis_points(10.0)), p11);

    let mid = interpolate_sabr_params_bilinear(
        1.5,
        7.5,
        &grid,
        (&[1.0, 2.0], &[5.0, 10.0]),
        SurfaceExtrapolationPolicy::Error,
        false,
    )
    .expect("interpolated params");

    // Geometric means for alpha and nu, arithmetic mean for rho.
    assert!((mid.alpha - 0.02).abs() < 1e-12);
    assert!((mid.nu - 0.4).abs() < 1e-12);
    assert!((mid.rho + 0.1).abs() < 1e-12);
    assert!((mid.beta - 0.5).abs() < 1e-12);
}

#[test]
fn published_cube_must_cover_quotes_even_when_the_boundary_smile_is_identical() {
    let base = date(2025, Month::January, 1);
    let expiry = date(2026, Month::January, 1);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.7408182206817179)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("discount");
    let market = MarketContext::new().insert(discount).expect("market");
    let mut p = params(base);
    p.vol_convention = SwaptionVolConvention::Normal;
    p.sabr_beta = 0.0;
    p.target_expiries = vec![1.0];
    p.target_tenors = vec![1.0, 3.0];
    let mut quotes = Vec::new();
    for tenor in [1, 3, 5] {
        for strike in [0.02, 0.025, 0.03, 0.035, 0.04] {
            quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
                id: QuoteId::new(format!("{tenor}-{strike}")),
                expiry,
                strike,
                maturity: date(2026 + tenor, Month::January, 5),
                vol: 0.01,
                quote_type: VolQuoteType::Normal,
                convention: SwaptionConventionId::new("USD"),
            }));
        }
    }
    let error = solve(&p, &quotes, &market, &CalibrationConfig::default())
        .expect_err("the 5Y market quote is outside the output grid");
    assert!(error.to_string().contains("out of bounds"), "{error}");
}
