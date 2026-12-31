use super::*;
use crate::api::schema::{
    CapFloorHullWhiteStepParams, HullWhiteStepParams, StudentTParams, SviSurfaceParams,
};
use crate::quotes::CdsTrancheQuote;
use crate::quotes::QuoteId;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::types::{CurveId, UnderlyingId};
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations_core::market::conventions::ids::{
    CdsConventionKey, CdsDocClause, SwaptionConventionId,
};
use finstack_quant_valuations_credit::cds_tranche::CdsTranchePricer;
use std::sync::Arc;
use time::Month;

fn build_flat_discount_curve(
    rate: f64,
    base_date: finstack_quant_core::dates::Date,
    curve_id: &str,
) -> DiscountCurve {
    DiscountCurve::flat(curve_id, base_date, rate, DayCount::Act365F).expect("flat discount curve")
}

fn build_student_t_market(
    base_date: finstack_quant_core::dates::Date,
    correlation: f64,
) -> MarketContext {
    let discount = DiscountCurve::flat("USD-OIS", base_date, 0.03, DayCount::Act365F)
        .expect("flat discount curve");
    let hazard = HazardCurve::builder("CDX_HAZARD")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(1.0, 0.5), (5.0, 0.5)])
        .build()
        .expect("hazard curve");
    let base_corr = BaseCorrelationCurve::builder("CDX_CORR")
        .knots([(3.0, correlation), (7.0, correlation)])
        .build()
        .expect("base correlation curve");
    let credit_index = CreditIndexData::builder()
        .homogeneous(2, 0.40)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(base_corr.clone()))
        .build()
        .expect("credit index");

    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
        .insert(base_corr)
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG", credit_index)
        .expect("credit index dependencies")
}

/// Independent two-name, one-quarter quote at ν = 32 and ρ = 0.3.
/// One default wipes the tranche. Independent 160-node Gauss-Hermite
/// and generalized Laguerre integration at each civil close gives terminal
/// default probability 0.207589248547361 and 83.0683271676805 expected
/// ACT/360 opening-balance days. Discount daily protection and the day-92
/// 500bp coupon at 3%, then convert to day-5 cash upfront.
const STUDENT_T_FIXTURE_UPFRONT_FRACTION: f64 = 0.195_467_649_941_249_4;

fn build_student_t_quote(upfront_fraction: f64) -> CdsTrancheQuote {
    let maturity = Date::from_calendar_date(2025, Month::June, 20).expect("valid maturity");
    CdsTrancheQuote {
        schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2025 - 03 - 20),
            calendar_id: "usny".into(),
        },
        terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2025 - 03 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        fit_tolerance: 1e-3,
        upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
        settlement_date: time::macros::date!(2025 - 03 - 25),
        credit_events: Vec::new(),
        id: QuoteId::new("TRANCHE-1"),
        index: "CDX.NA.IG".to_string(),
        series: 42,
        index_version: 1,
        attachment: 0.03,
        detachment: 0.07,
        maturity,
        upfront_fraction,
        coupon_bp: 500.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        },
    }
}

#[test]
fn student_t_step_calibrates_and_returns_scalar_output() {
    let base_date = Date::from_calendar_date(2025, Month::March, 20).expect("valid date");
    let params = StepParams::StudentT(StudentTParams {
        base_date,
        notional: 1_000_000.0,
        fit_id: "TRANCHE-1_STUDENT_T_DF".into(),
        tranche_instrument_id: "TRANCHE-1".to_string(),
        discount_curve_id: "USD-OIS".into(),
        initial_df: 20.0,
        df_bounds: (16.0, 48.0),
        correlation: 0.3,
    });
    let quotes = vec![MarketQuote::CdsTranche(build_student_t_quote(
        STUDENT_T_FIXTURE_UPFRONT_FRACTION,
    ))];
    let context = build_student_t_market(base_date, 0.25);

    let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
        .expect("Student-t step should calibrate");

    let StepOutput::StudentTFit(fit) = outcome.output else {
        unreachable!("expected a complete Student-t fit");
    };
    assert_eq!(fit.id, "TRANCHE-1_STUDENT_T_DF");
    let calibrated_df = fit.degrees_of_freedom;
    assert!(
        (calibrated_df - 32.0).abs() < 0.01,
        "expected calibrated df near 32.0, got {calibrated_df}"
    );
}

#[test]
fn student_t_fixture_upfront_matches_default_pricer() {
    let base_date = Date::from_calendar_date(2025, Month::March, 20).expect("valid date");
    let market = build_student_t_market(base_date, 0.3);
    let quote = build_student_t_quote(STUDENT_T_FIXTURE_UPFRONT_FRACTION);
    let build_context = crate::build::CreditBuildCtx::new(base_date, 25.0, "USD-OIS", "CDX.NA.IG");
    let instrument =
        crate::build::cds_tranche::build_cds_tranche_instrument(&quote, &build_context)
            .expect("shared tranche builder");
    let tranche = instrument;
    let (settlement, _) = tranche.upfront.expect("settlement-dated upfront");
    assert_eq!(
        settlement,
        Date::from_calendar_date(2025, Month::March, 25).expect("cash settlement date")
    );
    // Separate production build for the zero-upfront trade.
    let without_upfront = crate::build::cds_tranche::build_cds_tranche_instrument(
        &build_student_t_quote(0.),
        &build_context,
    )
    .expect("running coupon only");
    let pricer = CdsTranchePricer::with_fixed_correlation(
        CopulaSpec::student_t(32.0).expect("valid fixture df"),
        0.3,
    )
    .expect("valid pricer");
    let live = pricer
        .price_tranche(&without_upfront, &market, base_date)
        .expect("premium/protection leg PV")
        .amount();
    assert!((live - 0.19538733727377391).abs() < 1e-10);
    let full_trade_residual = pricer
        .price_tranche(&tranche, &market, base_date)
        .expect("complete settled quote")
        .amount();
    assert!(full_trade_residual.abs() < 1e-10);
}

#[test]
fn hull_white_quote_inputs_reject_shifted_black_without_a_displacement() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("base date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("expiry");
    let maturity = Date::from_calendar_date(2031, Month::January, 1).expect("maturity");
    let discount = build_flat_discount_curve(0.03, base_date, "USD-OIS");
    let swaption = VolQuote::SwaptionVol {
        id: QuoteId::new("SHIFTED-SWAPTION"),
        expiry,
        maturity,
        strike: 0.03,
        vol: 0.2,
        quote_type: VolQuoteType::ShiftedBlackLognormal,
        convention: SwaptionConventionId::new("USD"),
    };
    let error = prepare_hw_swaption_input(&swaption, &discount, Currency::USD, base_date)
        .expect_err("shifted swaption must be rejected before premium conversion");
    assert!(error.to_string().contains("no displacement"));

    let params = StepParams::CapFloorHullWhite(CapFloorHullWhiteStepParams {
        fit_tolerance: 1e-6,
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        fixed_kappa: Some(0.0342),
        initial_kappa: None,
        initial_sigma: None,
        index_id: "USD-SOFR-3M".into(),
        volatility_mode: HullWhiteVolatilityMode::Scalar,
    });
    let quotes = vec![MarketQuote::Vol(VolQuote::CapFloorVol {
        id: QuoteId::new("SHIFTED-CAP"),
        expiry: maturity,
        strike: 0.03,
        vol: 0.2,
        quote_type: VolQuoteType::ShiftedBlackLognormal,
        is_cap: true,
        include_first_coupon: false,
    })];
    let context = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let error = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
        .err()
        .expect("shifted cap must be rejected before premium conversion");
    assert!(error.to_string().contains("no displacement"));
}

#[test]
fn hull_white_step_builds_convention_driven_timing_roles() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("base date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("expiry");
    let maturity = Date::from_calendar_date(2027, Month::January, 5).expect("maturity");
    let discount = build_flat_discount_curve(0.03, base_date, "USD-OIS");
    let quote_at = |strike| VolQuote::SwaptionVol {
        id: QuoteId::new("USD-SWPTN-T2-LAG2"),
        expiry,
        maturity,
        strike,
        vol: 0.01,
        quote_type: VolQuoteType::Normal,
        convention: SwaptionConventionId::new("USD"),
    };

    for strike in [0.01, 0.10] {
        let error =
            prepare_hw_swaption_input(&quote_at(strike), &discount, Currency::USD, base_date)
                .expect_err("off-ATM quote");
        assert!(error.to_string().contains("requires ATM"));
    }
    // One ACT/360 coupon from Jan 5, 2026 to Jan 5, 2027 on a flat 3% continuous curve.
    let quote = quote_at(0.030037348556893335);
    let (prepared_quote, schedule) =
        prepare_hw_swaption_input(&quote, &discount, Currency::USD, discount.base_date())
            .expect("convention-driven HW input");
    // ACT/365F model times for expiry, T+2 start, maturity and Jan 7 payment.
    assert_eq!(prepared_quote.expiry, 1.0);
    assert_eq!(prepared_quote.tenor, 1.0);
    assert!((schedule.swap_start_time - 1.010958904109589).abs() < 1.0e-15);
    assert!((schedule.maturity_time - 2.010958904109589).abs() < 1.0e-15);
    assert_eq!(schedule.payment_times.len(), 1);
    assert!((schedule.payment_times[0] - 2.0164383561643837).abs() < 1.0e-15);
    // The same 3,650-day discount factor on two curve clocks.
    for (day_count, last_knot) in [
        (DayCount::Act365F, 10.0),
        (DayCount::Act360, 10.13888888888889),
    ] {
        for curve_date in [base_date, time::macros::date!(2024 - 01 - 02)] {
            let equivalent = DiscountCurve::builder("USD-OIS")
                .base_date(curve_date)
                .day_count(day_count)
                .knots([(0.0, 1.0), (last_knot, 0.7408182206817179)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("equivalent curve");
            let (other_quote, other_schedule) =
                prepare_hw_swaption_input(&quote, &equivalent, Currency::USD, base_date)
                    .expect("same dated quote on another curve clock");
            assert_eq!(other_quote.expiry, prepared_quote.expiry);
            assert_eq!(other_quote.tenor, prepared_quote.tenor);
            assert_eq!(other_schedule.payment_times, schedule.payment_times);
            assert_eq!(other_schedule.accruals, schedule.accruals);
            assert_eq!(other_schedule.swap_start_time, schedule.swap_start_time);
            assert_eq!(other_schedule.maturity_time, schedule.maturity_time);
        }
    }
}

#[test]
fn hull_white_step_persists_both_kappa_and_sigma_scalars() {
    // Fixed synthetic ATM inputs on a flat 3% continuous curve. Prepared offline
    // with HW1F kappa 0.05 and sigma 0.01 by integrating the delayed coupons
    // above the exercise boundary using truncated normal moments. The underlying
    // has annual ACT/360 periods, NYSE modified following and a two-day pay lag.
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let params = StepParams::HullWhite(HullWhiteStepParams {
        fit_tolerance: 1e-6,
        curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        initial_kappa: Some(0.04),
        initial_sigma: Some(0.008),
    });

    let quotes = [
        (
            "1Yx5Y",
            2026,
            2031,
            0.03003692916793818,
            0.008791177254789395,
        ),
        (
            "2Yx5Y",
            2027,
            2032,
            0.030036939258965136,
            0.008579267564607812,
        ),
        (
            "5Yx5Y",
            2030,
            2035,
            0.030037382188691734,
            0.007994039525632567,
        ),
    ]
    .map(|(tenor, expiry, maturity, strike, vol)| {
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new(format!("USD-SWPTN-VOL-{tenor}-ATM")),
            expiry: Date::from_calendar_date(expiry, Month::January, 1).expect("expiry"),
            maturity: Date::from_calendar_date(maturity, Month::January, 1).expect("maturity"),
            strike,
            vol,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        })
    });
    let context = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", base_date, 0.03, DayCount::Act365F).expect("flat curve"),
        )
        .expect("insert market curve");

    let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
        .expect("Hull-White step should calibrate");

    let StepOutput::Scalars(values) = outcome.output else {
        unreachable!("Hull-White calibration should return multiple scalar outputs");
    };
    assert!(
        values
            .iter()
            .any(|(key, _)| key.starts_with("USD-OIS_") && key.ends_with("KAPPA")),
        "expected calibrated kappa scalar output"
    );
    assert!(
        values
            .iter()
            .any(|(key, _)| key.starts_with("USD-OIS_") && key.ends_with("SIGMA")),
        "expected calibrated sigma scalar output"
    );
}

#[test]
fn cap_floor_hull_white_step_publishes_one_scalar_model() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let params = StepParams::CapFloorHullWhite(CapFloorHullWhiteStepParams {
        fit_tolerance: 1e-6,
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        fixed_kappa: Some(0.0342),
        initial_kappa: None,
        initial_sigma: None,
        index_id: "USD-SOFR-3M".into(),
        volatility_mode: HullWhiteVolatilityMode::Scalar,
    });

    // Independent USD SOFR quarterly strip. QuantLib SOFR/Federal Reserve
    // dates, ACT/360 index, 3% continuous flat DF, Gaussian bond options
    // at kappa 0.0342 and sigma 0.0095, inverted to a flat normal quote.
    let vol = 0.008944867141281006;
    let quotes = vec![MarketQuote::Vol(VolQuote::CapFloorVol {
        id: QuoteId::new("USD-CAP-VOL-20300101-0.0365"),
        expiry: Date::from_calendar_date(2030, Month::January, 1).expect("expiry"),
        strike: 0.0365,
        vol,
        quote_type: VolQuoteType::Normal,
        is_cap: true,
        include_first_coupon: false,
    })];
    let context = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
        .expect("insert market curve");

    let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
        .expect("cap/floor Hull-White step should calibrate");
    assert_eq!(
        outcome.report.metadata.get("frequency").map(String::as_str),
        Some("contractual")
    );

    let StepOutput::CapFloorHw1f(model) = outcome.output else {
        unreachable!("cap/floor Hull-White calibration must publish the fitted model");
    };
    assert!((model.kappa - 0.0342).abs() < 1e-12);
    let CapFloorHullWhiteVolatility::Scalar(sigma) = model.volatility else {
        unreachable!("expected constant sigma");
    };
    assert!((sigma - 0.0095).abs() < 1e-9, "{sigma}");
}

#[test]
fn cap_floor_hull_white_preserves_modified_following_month_end_payment() {
    // T+2 starts this term cap on 31 January. Its final 31 January 2026
    // accrual end is a Saturday, so modified following pays on 30 January.
    let base_date = Date::from_calendar_date(2025, Month::January, 29).expect("base date");
    let maturity = Date::from_calendar_date(2026, Month::January, 31).expect("maturity");
    let cap_params = CapFloorHullWhiteStepParams {
        fit_tolerance: 1e-6,
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        fixed_kappa: Some(0.0342),
        initial_kappa: None,
        initial_sigma: None,
        index_id: "USD-SOFR-3M".into(),
        volatility_mode: HullWhiteVolatilityMode::Scalar,
    };
    let (schedule, _) = prepare_hw_cap_schedule(&cap_params, maturity).expect("calendar schedule");
    let final_period = schedule.periods.last().expect("live final caplet");
    let expected_payment = finstack_quant_models::rates::clock::model_time(
        base_date,
        Date::from_calendar_date(2026, Month::January, 30).expect("payment"),
    );
    assert_eq!(final_period.payment_time, expected_payment);
    assert!(final_period.payment_time < final_period.end_time);
    let params = StepParams::CapFloorHullWhite(cap_params);
    let quotes = [MarketQuote::Vol(VolQuote::CapFloorVol {
        id: QuoteId::new("USD-CAP-EARLY-PAYMENT"),
        expiry: maturity,
        strike: 0.03,
        vol: 0.00931268918454457,
        quote_type: VolQuoteType::Normal,
        is_cap: true,
        include_first_coupon: false,
    })];
    let context = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
        .expect("insert market curve");
    let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
        .expect("valid term cap with an earlier adjusted payment");
    assert!(outcome.report.success);
}

#[test]
fn term_cap_quote_uses_the_benchmark_publication_calendar_for_reset() {
    use time::macros::date;
    let params = CapFloorHullWhiteStepParams {
        base_date: date!(2025 - 01 - 17),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-TERM".into(),
        index_id: "USD-SOFR-3M".into(),
        currency: Currency::USD,
        fit_tolerance: 1e-6,
        fixed_kappa: Some(0.0342),
        initial_kappa: None,
        initial_sigma: None,
        volatility_mode: HullWhiteVolatilityMode::Scalar,
    };
    let (schedule, _) =
        prepare_hw_cap_schedule(&params, date!(2025 - 05 - 14)).expect("USD term cap");
    assert_eq!(schedule.periods.len(), 2);
    let stub = schedule.periods.last().expect("final stub coupon");
    let time = |date| finstack_quant_models::rates::clock::model_time(params.base_date, date);
    // Good Friday is open on USNY and closed for the SOFR fixing. The coupon
    // starts Tuesday April 22, so its two-business-day reset is Thursday April 17.
    assert_eq!(stub.fixing_time, time(date!(2025 - 04 - 17)));
    assert_eq!(stub.index_start_time, time(date!(2025 - 04 - 22)));
    assert_eq!(stub.index_end_time, time(date!(2025 - 07 - 22)));
}

#[test]
fn cap_floor_hull_white_rejects_compounded_overnight_index() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("base date");
    let params = CapFloorHullWhiteStepParams {
        fit_tolerance: 1e-6,
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        fixed_kappa: Some(0.0342),
        initial_kappa: None,
        initial_sigma: None,
        index_id: "USD-SOFR-OIS".into(),
        volatility_mode: HullWhiteVolatilityMode::Scalar,
    };
    let error = prepare_hw_cap_schedule(
        &params,
        Date::from_calendar_date(2030, Month::January, 1).expect("maturity"),
    )
    .expect_err("overnight coupons cannot be reinterpreted as term coupons");
    assert!(error.to_string().contains("requires a term index"));
}

#[test]
fn piecewise_cap_floor_hull_white_step_persists_sigma_schedule() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let params = StepParams::CapFloorHullWhite(CapFloorHullWhiteStepParams {
        fit_tolerance: 1e-6,
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        fixed_kappa: Some(0.0342),
        initial_kappa: None,
        initial_sigma: None,
        index_id: "USD-SOFR-3M".into(),
        volatility_mode: HullWhiteVolatilityMode::Piecewise,
    });
    // Independent USD SOFR quarterly strip. QuantLib SOFR/Federal Reserve
    // dates, ACT/360 index, 3% continuous flat DF, Gaussian bond options
    // at kappa 0.0342 and sigma 0.0095, inverted to a flat normal quote.
    let vol = 0.008944867141281006;
    let quotes = vec![MarketQuote::Vol(VolQuote::CapFloorVol {
        id: QuoteId::new("USD-CAP-VOL-20300101-0.0365"),
        expiry: Date::from_calendar_date(2030, Month::January, 1).expect("expiry"),
        strike: 0.0365,
        vol,
        quote_type: VolQuoteType::Normal,
        is_cap: true,
        include_first_coupon: false,
    })];
    let context = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
        .expect("insert market curve");

    let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
        .expect("piecewise cap/floor calibration");
    let StepOutput::CapFloorHw1f(model) = outcome.output else {
        unreachable!("piecewise cap/floor calibration must publish the fitted model");
    };
    assert_eq!(model.key.index_id.as_str(), "USD-SOFR-3M");
    let CapFloorHullWhiteVolatility::Dated { dates, values } = model.volatility else {
        unreachable!("expected piecewise sigma");
    };
    assert_eq!(dates, [base_date]);
    assert!((values[0] - 0.0095).abs() < 1e-9, "{values:?}");
}

#[test]
fn svi_surface_step_builds_surface_from_option_vol_quotes() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry_1 = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
    let expiry_2 = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    // ACT/365F, 181 and 365 calendar days from Jan 1.
    let t1 = 0.4958904109589041;
    let t2 = 1.0;

    let params = StepParams::SviSurface(SviSurfaceParams {
        expiry_extrapolation: crate::api::schema::FittedExpiryExtrapolation::Error,

        slice_vol_tolerance: 0.005,
        fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
            seed: finstack_quant_models::volatility::svi::SviParams::new(0.04, 0.1, 0., 0., 0.1)
                .expect("interior seed"),
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 300,
            density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
            density_tolerance: 1e-10,
        },
        vol_surface_id: "SPX-SVI".to_string(),
        base_date,
        underlying_ticker: "SPX".to_string(),
        discount_curve_id: Some("USD-OIS".into()),
        target_expiries: vec![t1, t2],
        target_strikes: vec![80.0, 90.0, 100.0, 110.0, 120.0],
        spot_override: None,
        dividend_yield_override: None,
    });

    let quotes = vec![
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-1-80"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_1,
            strike: 80.0,
            vol: 0.30,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-1-90"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_1,
            strike: 90.0,
            vol: 0.24,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-1-100"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_1,
            strike: 100.0,
            vol: 0.20,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-1-110"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_1,
            strike: 110.0,
            vol: 0.22,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-1-120"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_1,
            strike: 120.0,
            vol: 0.27,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-2-80"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_2,
            strike: 80.0,
            vol: 0.32,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-2-90"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_2,
            strike: 90.0,
            vol: 0.27,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-2-100"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_2,
            strike: 100.0,
            vol: 0.23,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-2-110"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_2,
            strike: 110.0,
            vol: 0.24,
        }),
        MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-2-120"),
            underlying: UnderlyingId::new("SPX"),
            expiry: expiry_2,
            strike: 120.0,
            vol: 0.28,
        }),
    ];

    let context = crate::test_support::spx_market()
        .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
        .expect("insert market curve");

    let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
        .expect("SVI step should build a surface");

    let StepOutput::Surface(surface) = outcome.output else {
        unreachable!("SVI calibration should return a surface output");
    };
    assert_eq!(surface.id(), &CurveId::from("SPX-SVI"));
    assert_eq!(surface.grid_shape(), (2, 5));
    let atm_vol = finstack_quant_models::volatility::get_surface_vol(&surface, t1, 100.0)
        .expect("ATM point should exist");
    assert!(outcome.report.success);
    assert!((atm_vol - 0.20).abs() <= 0.005);
    assert!(
        atm_vol > 0.0 && atm_vol < 1.0,
        "ATM SVI vol should be in a realistic range, got {atm_vol}"
    );
}

#[test]
fn passing_runtime_gate_keeps_a_target_validation_failure() {
    let failed = CalibrationReport::for_type_with_tolerance(
        "vol_surface",
        std::collections::BTreeMap::new(),
        0,
        1e-6,
    )
    .with_validation_result(false, Some("SABR butterfly-spread arbitrage".to_string()));
    let report = attach_validation_result(failed, Ok(()), &CalibrationConfig::default());
    assert!(!report.validation_passed);
    assert!(!report.success);
    assert_eq!(
        report.validation_error.as_deref(),
        Some("SABR butterfly-spread arbitrage")
    );
}
