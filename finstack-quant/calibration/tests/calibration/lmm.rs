//! Bermudan LMM calibration and pricing through the public API.

#[path = "../support/lmm.rs"]
mod fixtures;

use finstack_quant_calibration::calibrate_bermudan_lmm_base_vol;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::black76_price;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_rates::swaption::{
    BermudanSchedule, BermudanSwaption, BermudanSwaptionLmmPricer, lmm_bermudan_mc_config,
};
use fixtures::{SURFACE_VOL, test_discount_curve, test_surface, test_swaption};
use time::Month;

#[test]
fn public_helper_produces_positive_finite_override() {
    let as_of = Date::from_calendar_date(2025, Month::January, 17).expect("as of");
    let market = MarketContext::new()
        .insert(test_discount_curve(as_of, "D"))
        .expect("insert market curve")
        .insert_surface(test_surface(as_of));
    let base_vol = calibrate_bermudan_lmm_base_vol(&test_swaption(), &market, as_of)
        .expect("LMM base-vol calibration");

    use finstack_quant_core::market_data::term_structures::{NelsonSiegelModel, ParametricCurve};
    let native = ParametricCurve::builder("D")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .model(NelsonSiegelModel::ns(0.03, 0.0, 0.0, 2.0).expect("flat analytic model"))
        .build()
        .expect("analytic discount source");
    let analytic_market = MarketContext::new()
        .insert(native)
        .expect("insert native curve")
        .insert_surface(test_surface(as_of));
    let analytic_vol = calibrate_bermudan_lmm_base_vol(&test_swaption(), &analytic_market, as_of)
        .expect("analytic curve LMM fit");
    assert!((base_vol - analytic_vol).abs() < 1e-12);
    assert!(base_vol.is_finite() && base_vol > 0.0);
    assert!(
        (base_vol - SURFACE_VOL).abs() > 1.0e-6,
        "the forward-loading scale must not be the raw swaption quote"
    );
}

#[test]
fn lmm_uses_source_clock_and_requires_observed_coordinates() {
    use finstack_quant_core::dates::{DayCount, VolatilityClock};
    let day = time::macros::date!(2025 - 01 - 17);
    let mut swaption = test_swaption();
    swaption.instrument_pricing_overrides.model_config.vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    let run = |base, day_count, emax, kmax, dated| {
        let mut builder = VolSurface::builder("USD-SWPNVOL")
            .expiries(&[0.001, emax])
            .secondary_values(&[0.001, kmax])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2, 0.2])
            .row(&[0.2, 0.2]);
        if dated {
            builder = builder.expiry_clock(
                VolatilityClock::new(base, day_count, Default::default()).expect("clock"),
            );
        }
        let market = MarketContext::new()
            .insert(test_discount_curve(day, "D"))
            .expect("discount")
            .insert_surface(builder.build().expect("vols"));
        calibrate_bermudan_lmm_base_vol(&swaption, &market, day)
    };
    let ref_vol = run(day, DayCount::Act365F, 10.0, 0.20, true).expect("source");
    let other = run(day, DayCount::Act360, 10.0, 0.20, true).expect("different annualization");
    assert!((other / ref_vol - (365.0_f64 / 360.0).sqrt()).abs() < 1e-12);
    assert!(run(day, DayCount::Act365F, 10.0, 0.20, false).is_err());
    assert!(
        run(
            day - time::Duration::days(1),
            DayCount::Act365F,
            10.0,
            0.20,
            true
        )
        .is_err()
    );
    // The contractual three-year exercise is 3.0417 ACT/360 years.
    assert!(run(day, DayCount::Act365F, 3.02, 0.20, true).is_ok());
    assert!(run(day, DayCount::Act360, 3.02, 0.20, true).is_err());
    assert!(run(day, DayCount::Act365F, 1.0, 0.20, true).is_err());
    assert!(run(day, DayCount::Act365F, 10.0, 0.01, true).is_err());
}

#[test]
fn public_helper_matches_exact_one_forward_displaced_black_premium() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::math::interp::InterpStyle;

    // Ten-year expiry and one one-year forward reproduce the supported
    // low-rate case where the old instantaneous conversion overpriced by 7.7%.
    let as_of = time::macros::date!(2025 - 01 - 01);
    let start = time::macros::date!(2034 - 12 - 30);
    let end = time::macros::date!(2035 - 12 - 30);
    let mut swaption = test_swaption();
    swaption.underlying_fixed_leg.start = start;
    swaption.underlying_fixed_leg.end = end;
    swaption.underlying_fixed_leg.day_count = DayCount::Act365F;
    swaption.underlying_float_leg.start = start;
    swaption.underlying_float_leg.end = end;
    swaption.underlying_float_leg.day_count = DayCount::Act365F;
    swaption.exercise_schedule = BermudanSchedule::new(vec![start]);
    let rate = 1.005_f64.ln();
    let curve = DiscountCurve::builder("D")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (20.0, (-rate * 20.0).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("low-rate curve");
    let surface = VolSurface::builder("USD-SWPNVOL")
        .expiry_clock(
            finstack_quant_core::dates::VolatilityClock::new(
                as_of,
                finstack_quant_core::dates::DayCount::Act365F,
                Default::default(),
            )
            .expect("source clock"),
        )
        .expiries(&[0.001, 12.0])
        .secondary_values(&[0.001, 0.20])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.50, 0.50])
        .row(&[0.50, 0.50])
        .build()
        .expect("Black surface");
    let market = MarketContext::new()
        .insert(curve.clone())
        .expect("insert market curve")
        .insert_surface(surface);
    let base_vol = calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of)
        .expect("one-forward calibration");
    let params = BermudanSwaptionLmmPricer::build_lmm_params(&swaption, &curve, as_of, base_vol)
        .expect("one-forward structure");

    assert_eq!(params.num_forwards, 1);
    assert_eq!(params.tenors[0], 10.0);
    assert!((params.initial_forwards[0] - 0.005).abs() < 1e-14);
    assert!((params.displacements[0] - 0.005).abs() < 1e-14);
    let model_premium = black76_price(
        params.initial_forwards[0] + params.displacements[0],
        params.initial_forwards[0] + params.displacements[0],
        base_vol,
        params.tenors[0],
        finstack_quant_models::types::OptionType::Call,
    )
    .expect("valid option inputs");
    let market_premium = black76_price(
        params.initial_forwards[0],
        params.initial_forwards[0],
        0.50,
        params.tenors[0],
        finstack_quant_models::types::OptionType::Call,
    )
    .expect("valid option inputs");
    assert!(
        (model_premium - market_premium).abs() < 1e-14,
        "conversion must preserve the canonical Black premium: model={model_premium}, market={market_premium}"
    );
    // Independent analytical ATM Black premium, per unit annuity.
    // Verified to 1e-14 with libm::erfc-backed `norm_cdf`.
    let expected_premium = 0.002_854_023_497_798_254_7;
    assert!(
        (model_premium - expected_premium).abs() < 1e-14,
        "finite-expiry premium mismatch: model={model_premium}, market={expected_premium}"
    );
    assert!((base_vol - 0.25).abs() > 0.01);
}

#[test]
fn calibration_rejects_contract_without_remaining_exercises() {
    let swaption = test_swaption();
    let as_of = *swaption
        .exercise_schedule
        .exercise_dates
        .last()
        .expect("last exercise");
    let market = MarketContext::new()
        .insert(test_discount_curve(as_of, "D"))
        .expect("insert market curve");
    let error = calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of)
        .expect_err("no remaining option to calibrate")
        .to_string();
    assert!(
        error.contains("future exercise"),
        "unexpected error: {error}"
    );
}

#[test]
fn calibration_rejects_overnight_compounding_before_surface_lookup() {
    let as_of = Date::from_calendar_date(2025, Month::January, 17).expect("as of");
    let market = MarketContext::new()
        .insert(test_discount_curve(as_of, "USD-OIS"))
        .expect("insert market curve");
    let mut swaption = test_swaption();
    swaption.underlying_fixed_leg.discount_curve_id = "USD-OIS".into();
    swaption.underlying_float_leg.discount_curve_id = "USD-OIS".into();
    swaption.underlying_float_leg.forward_curve_id = "USD-OIS".into();
    swaption.underlying_float_leg.compounding =
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let error = calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of)
        .expect_err("overnight compounding lies outside the LMM domain")
        .to_string();
    assert!(
        error.contains("LMM unsupported contract") && error.contains("simple compounding"),
        "unexpected error: {error}"
    );
    assert!(
        !error.contains("surface"),
        "calibration attempted a volatility-surface lookup: {error}"
    );
}

fn bermudan_envelope_json(swaption: BermudanSwaption) -> String {
    let envelope = finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope::new(
        finstack_quant_valuations::instruments::json_loader::InstrumentJson::BermudanSwaption(
            swaption,
        ),
    );
    serde_json::to_string(&envelope).expect("serialize Bermudan envelope")
}

#[test]
fn from_json_matches_typed_helper() {
    let as_of = Date::from_calendar_date(2025, Month::January, 17).expect("as of");
    let market = MarketContext::new()
        .insert(test_discount_curve(as_of, "D"))
        .expect("insert market curve")
        .insert_surface(test_surface(as_of));
    let swaption = test_swaption();
    let typed = calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of)
        .expect("typed LMM base-vol calibration");
    let parsed = BermudanSwaption::from_envelope_json(&bermudan_envelope_json(swaption))
        .expect("parse Bermudan envelope");
    let from_json = calibrate_bermudan_lmm_base_vol(&parsed, &market, as_of)
        .expect("JSON LMM base-vol calibration");
    assert_eq!(typed, from_json);
}

#[test]
fn from_json_rejects_non_bermudan_instrument() {
    let bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::fixed(
        "TEST-BOND",
        Money::from((1_000_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        Date::from_calendar_date(2024, Month::January, 1).expect("start"),
        Date::from_calendar_date(2034, Month::January, 1).expect("end"),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond");
    let envelope = finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope::new(
        finstack_quant_valuations::instruments::json_loader::InstrumentJson::Bond(bond),
    );
    let json = serde_json::to_string(&envelope).expect("serialize bond envelope");
    let err = BermudanSwaption::from_envelope_json(&json)
        .expect_err("non-Bermudan instrument must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("bermudan_swaption") && msg.contains("bond"),
        "unexpected kind-check error: {msg}"
    );
}

#[test]
fn pricing_consumes_override_without_reading_surface() {
    let as_of = Date::from_calendar_date(2025, Month::January, 17).expect("as of");
    let curve = test_discount_curve(as_of, "D");
    let calibration_market = MarketContext::new()
        .insert(curve.clone())
        .expect("insert market curve")
        .insert_surface(test_surface(as_of));
    let mut swaption = test_swaption();
    let base_vol = calibrate_bermudan_lmm_base_vol(&swaption, &calibration_market, as_of)
        .expect("LMM base-vol calibration");
    swaption
        .instrument_pricing_overrides
        .model_config
        .lmm_base_vol = Some(base_vol);

    let pricing_market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let pricer = BermudanSwaptionLmmPricer::with_config(Hw1fMcConfig {
        num_paths: 32,
        min_steps_between_events: 1,
        ..lmm_bermudan_mc_config()
    });
    let result = pricer
        .price_dyn(&swaption, &pricing_market, as_of)
        .expect("pricing with explicit LMM base vol and no surface");

    assert!(result.value.amount().is_finite());
}

#[test]
fn pricing_rejects_missing_or_invalid_override_before_surface_lookup() {
    let as_of = Date::from_calendar_date(2025, Month::January, 17).expect("as of");
    let market = MarketContext::new()
        .insert(test_discount_curve(as_of, "D"))
        .expect("insert market curve");
    let pricer = BermudanSwaptionLmmPricer::with_config(Hw1fMcConfig {
        num_paths: 8,
        min_steps_between_events: 1,
        ..lmm_bermudan_mc_config()
    });

    for invalid in [None, Some(0.0), Some(-0.1), Some(f64::NAN)] {
        let mut swaption = test_swaption();
        swaption
            .instrument_pricing_overrides
            .model_config
            .lmm_base_vol = invalid;
        let error = pricer
            .price_dyn(&swaption, &market, as_of)
            .expect_err("invalid LMM base vol must fail")
            .to_string();
        assert!(error.contains("lmm_base_vol"), "unexpected error: {error}");
        assert!(
            !error.contains("surface"),
            "pricing attempted a volatility-surface lookup: {error}"
        );
    }
}
