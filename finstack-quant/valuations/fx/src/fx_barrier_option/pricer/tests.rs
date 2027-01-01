use super::*;
use crate::fx_barrier_option::types::FxBarrierOption;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::BarrierType;
use finstack_quant_core::types::PayoutTiming;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::Monitoring;
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, Pricer, PricingError};
use std::sync::Arc;
use time::Month;

#[test]
fn analytical_barrier_error_preserves_category_and_context() {
    let mut inst = FxBarrierOption::example().expect("example");
    let start = inst.monitoring_start_date.expect("example start");
    inst.monitoring = Monitoring::Discrete {
        observation_dates: vec![start, inst.expiry],
    };

    let error = FxBarrierOptionAnalyticalPricer
        .price_dyn(&inst, &MarketContext::new(), start)
        .expect_err("discrete contract must reject analytical model");
    let PricingError::InvalidInput { context, .. } = error else {
        panic!("monitoring/model mismatch must remain an invalid-input error");
    };
    assert_eq!(context.instrument_id.as_deref(), Some(inst.id.as_str()));
    assert_eq!(
        context.instrument_type,
        Some(InstrumentType::FxBarrierOption)
    );
    assert_eq!(context.model, Some(ModelKey::FxBarrierBSContinuous));
    assert!(
        context
            .curve_ids
            .contains(&inst.domestic_discount_curve_id.to_string())
    );
    assert!(context.curve_ids.contains(&inst.vol_surface_id.to_string()));
}

#[test]
fn analytical_barrier_rejects_future_monitoring_before_market_lookup() {
    let mut inst = FxBarrierOption::example().expect("example");
    let as_of = inst.monitoring_start_date.expect("example start");
    inst.monitoring_start_date = Some(inst.expiry);
    let error = FxBarrierOptionAnalyticalPricer
        .price_dyn(&inst, &MarketContext::new(), as_of)
        .expect_err("future monitoring");
    assert!(error.to_string().contains("Future FX barrier monitoring"));
    let PricingError::InvalidInput { context, .. } = error else {
        panic!("expected invalid-input error");
    };
    assert_eq!(context.model, Some(ModelKey::FxBarrierBSContinuous));
    assert_eq!(context.instrument_id.as_deref(), Some(inst.id.as_str()));
    let default_error = inst
        .value(&MarketContext::new(), as_of)
        .expect_err("future monitoring");
    assert!(
        default_error
            .to_string()
            .contains("Future FX barrier monitoring")
    );
}

#[test]
fn mc_expiry_only_down_out_call_matches_vanilla() {
    let mut inst = FxBarrierOption::example().expect("example");
    let as_of = inst.monitoring_start_date.expect("example start");
    inst.expiry = as_of + time::Duration::days(365);
    inst.monitoring_start_date = Some(inst.expiry);
    inst.barrier_type = BarrierType::DownAndOut;
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.15);
    let mut market = MarketContext::new().insert_price(
        "EURUSD-SPOT",
        MarketScalar::unitless(1.20).expect("valid scalar"),
    );
    for id in ["USD-OIS", "EUR-OIS"] {
        market = market
            .insert(
                DiscountCurve::builder(id)
                    .base_date(as_of)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("flat curve"),
            )
            .expect("insert market curve");
    }
    let pricer = FxBarrierOptionMcPricer {
        config: PathDependentPricerConfig {
            num_paths: 65_536,
            steps_per_year: 1.0,
            min_steps: 1,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    };
    // K > H makes the terminal barrier redundant for a call. Include a
    // barrier already breached today to detect any pre-start monitoring.
    // QuantLib 1.43 BlackCalculator, USD for EUR 1m, one year of 15% vol.
    for (strike, barrier, expected) in [
        (1.15, 1.10, 95_152.850_368_216_27),
        (1.25, 1.21, 49_421.830_382_991_45),
    ] {
        inst.strike = strike;
        inst.barrier = barrier;
        let result = pricer.price_dyn(&inst, &market, as_of).expect("mc price");
        let Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(
            diagnostics,
        )) = result.details
        else {
            panic!("mc diagnostics");
        };
        assert!(
            (result.value.amount() - expected).abs()
                < 5.0 * diagnostics.standard_error.expect("sampling error"),
            "expiry-only barrier must equal vanilla within MC uncertainty: actual={}, expected={expected}, stderr={}",
            result.value.amount(),
            diagnostics.standard_error.expect("sampling error")
        );
    }
}

#[test]
fn expired_up_and_in_call_returns_intrinsic_when_hit() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.option_type = OptionType::Call;
    inst.barrier_type = BarrierType::UpAndIn;
    inst.strike = 1.10;
    inst.barrier = 1.20;
    inst.rebate = None;
    inst.observed_barrier_breached = Some(true);

    let per_unit = expired_barrier_value_per_unit(&inst, 1.25).expect("expired value");
    assert!((per_unit - 0.15).abs() < 1e-12);
}

#[test]
fn expired_down_and_out_put_returns_intrinsic_when_not_hit() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.option_type = OptionType::Put;
    inst.barrier_type = BarrierType::DownAndOut;
    inst.strike = 1.10;
    inst.barrier = 0.90;
    inst.rebate = None;
    inst.observed_barrier_breached = Some(false);

    // Barrier not hit at expiry => down-and-out stays active => intrinsic applies.
    let per_unit = expired_barrier_value_per_unit(&inst, 1.00).expect("expired value");
    assert!((per_unit - 0.10).abs() < 1e-12);
}

#[test]
fn processed_knockout_rebate_is_paid_exactly_once_across_expiry() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.barrier_type = BarrierType::UpAndOut;
    inst.observed_barrier_breached = Some(true);
    inst.rebate = Some(Money::from((50_000_i64, Currency::USD)));
    inst.rebate_timing = Some(PayoutTiming::AtHit);
    inst.monitoring = Monitoring::Continuous;
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.15);
    let before = inst.expiry - time::Duration::days(1);
    let after = inst.expiry + time::Duration::days(1);
    let mut market = MarketContext::new().insert_price(
        "EURUSD-SPOT",
        MarketScalar::unitless(1.25).expect("valid scalar"),
    );
    for id in ["USD-OIS", "EUR-OIS"] {
        market = market
            .insert(
                DiscountCurve::builder(id)
                    .base_date(before)
                    .knots([(0.0, 1.0), (1.0, 1.0)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
    }
    // Outstanding USD after a confirmed hit with zero discount rates.
    for (timing, remaining) in [
        (PayoutTiming::AtHit, [0.0, 0.0, 0.0]),
        (PayoutTiming::AtExpiry, [50_000.0, 50_000.0, 0.0]),
    ] {
        inst.rebate_timing = Some(timing);
        inst.at_hit_payment = (timing == PayoutTiming::AtHit).then_some(
            finstack_quant_valuations_core::instruments::AtHitPayment::Discharged {
                hit_date: before,
                discharge_date: before,
            },
        );
        for (as_of, remaining) in [before, inst.expiry, after].into_iter().zip(remaining) {
            for result in [
                FxBarrierOptionAnalyticalPricer.price_dyn(&inst, &market, as_of),
                FxBarrierOptionMcPricer::new().price_dyn(&inst, &market, as_of),
            ] {
                let pv = result.expect("processed hit value").value.amount();
                assert!((pv - remaining).abs() < 1e-8);
            }
        }
    }
    // The hit alone cannot establish settlement.
    inst.rebate_timing = Some(PayoutTiming::AtHit);
    assert!(expired_barrier_value_per_unit(&inst, 1.25).is_err());
    inst.at_hit_payment = Some(
        finstack_quant_valuations_core::instruments::AtHitPayment::Discharged {
            hit_date: inst.expiry,
            discharge_date: inst.expiry,
        },
    );
    assert_eq!(
        expired_barrier_value_per_unit(&inst, 1.25).expect("settled"),
        0.0
    );
    // A knock-in no-hit rebate is only determined at expiry: at-hit timing
    // is rejected, and at-expiry timing matures the rebate.
    inst.barrier_type = BarrierType::UpAndIn;
    inst.observed_barrier_breached = Some(false);
    inst.at_hit_payment = None;
    assert!(inst.validate().is_err());
    assert!(expired_barrier_value_per_unit(&inst, 1.15).is_err());
    inst.rebate_timing = Some(PayoutTiming::AtExpiry);
    let rebate = expired_barrier_value_per_unit(&inst, 1.15).expect("KI rebate");
    assert!((rebate - 0.05).abs() < 1e-14);
}

#[test]
fn expired_up_and_out_with_hit_pays_rebate_only() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.option_type = OptionType::Call;
    inst.barrier_type = BarrierType::UpAndOut;
    inst.strike = 1.10;
    inst.barrier = 1.20;
    // Total rebate = 0.02 USD per EUR on the 1m EUR example notional.
    inst.rebate = Some(Money::from((20_000_i64, Currency::USD)));
    inst.observed_barrier_breached = Some(true);

    inst.rebate_timing = Some(PayoutTiming::AtExpiry);
    // A recorded hit leaves only the explicitly deferred rebate unpaid.
    let per_unit = expired_barrier_value_per_unit(&inst, 1.25).expect("expired value");
    assert!((per_unit - 0.02).abs() < 1e-12);
}

#[test]
fn expired_up_and_in_with_no_hit_pays_rebate_only() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.option_type = OptionType::Call;
    inst.barrier_type = BarrierType::UpAndIn;
    inst.strike = 1.10;
    inst.barrier = 1.20;
    // Total rebate = 0.02 USD per EUR on the 1m EUR example notional.
    inst.rebate = Some(Money::from((20_000_i64, Currency::USD)));
    inst.rebate_timing = Some(PayoutTiming::AtExpiry);
    inst.observed_barrier_breached = Some(false);

    let per_unit = expired_barrier_value_per_unit(&inst, 1.25).expect("expired value");
    assert!((per_unit - 0.02).abs() < 1e-12);
}

#[test]
fn expired_fx_barrier_requires_observed_state() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.observed_barrier_breached = None;

    let err = expired_barrier_value_per_unit(&inst, 1.25).expect_err("missing observed state");
    assert!(
        err.to_string().contains("observed_barrier_breached"),
        "unexpected error: {err}"
    );
}

#[test]
fn validation_allows_barrier_equal_to_strike() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.strike = 1.10;
    inst.barrier = 1.10;

    inst.validate()
        .expect("equal strike/barrier should remain valid");
}

#[test]
fn expired_analytical_value_only_requires_observed_state_and_spot() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let mut option = FxBarrierOption::example().expect("example");
    option.expiry = as_of;
    option.monitoring = Monitoring::Continuous;
    option.option_type = OptionType::Call;
    option.barrier_type = BarrierType::UpAndIn;
    option.rebate = Some(Money::from((20_000_i64, Currency::USD)));
    option.rebate_timing = Some(PayoutTiming::AtExpiry);
    option.observed_barrier_breached = Some(false);

    let market = MarketContext::new().insert_price(
        "EURUSD-SPOT",
        MarketScalar::unitless(1.25).expect("valid scalar"),
    );

    let pv = option
        .value(&market, as_of)
        .expect("expired analytical value");
    assert!(
        (pv.amount() - 20_000.0).abs() < 1e-8,
        "expired FX barrier should settle from observed state and spot only, got {}",
        pv.amount()
    );
}

#[test]
fn analytical_pricer_handles_zero_vol_knock_in_rebate_end_to_end() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let mut option = FxBarrierOption::builder()
        .id("FXBAR-ZERO-VOL-UPIN".into())
        .strike(1.10)
        .barrier(1.20)
        .rebate(Money::from((20_000_i64, Currency::USD)))
        .rebate_timing(PayoutTiming::AtExpiry)
        .option_type(OptionType::Call)
        .barrier_type(BarrierType::UpAndIn)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .monitoring(Monitoring::Continuous)
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
        .vol_surface_id("EURUSD-VOL".into())
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("fx barrier option");
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("dom curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("for curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("EURUSD-VOL")
                .expiries(&[0.25, 0.5, 1.0])
                .secondary_values(&[1.0, 1.1, 1.2])
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .row(&[0.0, 0.0, 0.0])
                .row(&[0.0, 0.0, 0.0])
                .row(&[0.0, 0.0, 0.0])
                .build()
                .expect("vol surface"),
        )
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        );

    let pv = option.value(&market, as_of).expect("fx barrier pv");
    assert!(
        (pv.amount() - 20_000.0).abs() < 1e-8,
        "zero-vol no-hit knock-in rebate should settle at rebate * notional, got {}",
        pv.amount()
    );
    assert_eq!(pv.currency(), Currency::USD);
}

#[test]
fn analytical_pricer_finite_vol_rebate_delta_matches_closed_form_and_notional() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let notional = 1_000_000.0;
    let rebate = 20_000.0;

    let build_option = |id: &str, rebate: Option<f64>| {
        FxBarrierOption::builder()
            .id(id.into())
            .strike(1.10)
            .barrier(1.20)
            .rebate_opt(
                rebate
                    .map(|amount| Money::new(amount, Currency::USD).expect("valid money fixture")),
            )
            .rebate_timing_opt(rebate.map(|_| PayoutTiming::AtExpiry))
            .option_type(OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .monitoring_start_date(as_of)
            .expiry(expiry)
            .notional(Money::new(notional, Currency::EUR).expect("valid money fixture"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id("USD-OIS".into())
            .foreign_discount_curve_id("EUR-OIS".into())
            .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
            .vol_surface_id("EURUSD-VOL".into())
            .attributes(finstack_quant_core::types::Attributes::new())
            .build()
            .expect("finite-vol FX barrier option")
    };

    let base_option = build_option("FXBAR-FINITE-VOL-NO-REBATE", None);
    let rebate_option = build_option("FXBAR-FINITE-VOL-REBATE", Some(rebate));
    let domestic_rate: f64 = 0.03;
    let foreign_rate: f64 = 0.01;
    let volatility: f64 = 0.15;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([
                    (0.0, 1.0),
                    (
                        5.0,
                        finstack_quant_core::math::Compounding::Continuous
                            .df_from_rate(domestic_rate, 5.0)
                            .expect("continuous zero rate"),
                    ),
                ])
                .interp(InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("domestic curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([
                    (0.0, 1.0),
                    (
                        5.0,
                        finstack_quant_core::math::Compounding::Continuous
                            .df_from_rate(foreign_rate, 5.0)
                            .expect("continuous zero rate"),
                    ),
                ])
                .interp(InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("foreign curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("EURUSD-VOL")
                .expiries(&[0.5, 1.0, 2.0])
                .secondary_values(&[1.0, 1.1, 1.2])
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .row(&[volatility, volatility, volatility])
                .row(&[volatility, volatility, volatility])
                .row(&[volatility, volatility, volatility])
                .build()
                .expect("vol surface"),
        )
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        );

    let base_pv = base_option
        .value(&market, as_of)
        .expect("finite-vol FX barrier price without rebate");
    let rebate_pv = rebate_option
        .value(&market, as_of)
        .expect("finite-vol FX barrier price with rebate");

    // QuantLib 1.43 AnalyticBarrierEngine (zero rebate), plus the discounted
    // lognormal first-passage probability for USD 20k paid at expiry. The
    // two-cent rebate tolerance permits numerical CDF differences.
    assert!((base_pv.amount() - 2_017.157_559_426_988_7).abs() < 0.01);
    assert!((rebate_pv.amount() - 13_300.528_036_287_504).abs() < 0.01);
    assert!((rebate_pv.amount() - base_pv.amount() - 11_283.370_476_860_515).abs() < 0.02);
    assert_eq!(base_pv.currency(), Currency::USD);
    assert_eq!(rebate_pv.currency(), Currency::USD);
}

#[test]
fn validation_rejects_currency_mismatch_and_invalid_numeric_fields() {
    let mut mismatched = FxBarrierOption::example().expect("example");
    mismatched.notional = Money::from((1_000_000_i64, Currency::USD));
    let err = mismatched.validate().expect_err("currency mismatch");
    assert!(err.to_string().contains("Currency mismatch"));

    let mut bad_strike = FxBarrierOption::example().expect("example");
    bad_strike.strike = 0.0;
    assert!(
        bad_strike
            .validate()
            .expect_err("bad strike")
            .to_string()
            .contains("strike")
    );

    let mut bad_barrier = FxBarrierOption::example().expect("example");
    bad_barrier.barrier = f64::NAN;
    assert!(
        bad_barrier
            .validate()
            .expect_err("bad barrier")
            .to_string()
            .contains("barrier")
    );

    let mut bad_notional = FxBarrierOption::example().expect("example");
    bad_notional.notional = Money::from((0_i64, Currency::EUR));
    assert!(
        bad_notional
            .validate()
            .expect_err("bad notional")
            .to_string()
            .contains("notional")
    );
}

#[test]
fn resolve_fx_spot_uses_fx_matrix_when_spot_id_is_absent() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut inst = FxBarrierOption::example().expect("example");
    inst.fx_spot_id = None;

    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.15)])
        .expect("valid quote");
    let market = MarketContext::new().insert_fx(FxMatrix::new(provider, None));

    let spot = resolve_fx_spot(&inst, &market, as_of).expect("fx matrix spot");
    assert!((spot - 1.15).abs() < 1e-12);
}

#[test]
fn resolve_fx_spot_requires_valid_spot_source() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut no_matrix = FxBarrierOption::example().expect("example");
    no_matrix.fx_spot_id = None;
    let err =
        resolve_fx_spot(&no_matrix, &MarketContext::new(), as_of).expect_err("missing matrix");
    assert!(err.to_string().contains("fx_matrix"));

    let mut price_scalar = FxBarrierOption::example().expect("example");
    price_scalar.fx_spot_id = Some("EURUSD-SPOT".into());
    let price_market = MarketContext::new().insert_price(
        "EURUSD-SPOT",
        MarketScalar::price(Money::new(1.10, Currency::USD).expect("valid money fixture")),
    );
    let spot = resolve_fx_spot(&price_scalar, &price_market, as_of).expect("price scalar spot");
    assert!((spot - 1.10).abs() < 1e-12);

    let bad_market = MarketContext::new().insert_price(
        "EURUSD-SPOT",
        MarketScalar::unitless(0.0).expect("valid scalar"),
    );
    let err = resolve_fx_spot(&price_scalar, &bad_market, as_of).expect_err("bad scalar");
    assert!(err.to_string().contains("spot must be finite and > 0"));
}

/// Regression: MC pricer must honour option_type for puts.
///
/// The discrete and continuous contracts have different crossing events.
#[test]
fn mc_barrier_put_honours_option_type() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    // Deep-ITM down-and-out put: spot=1.10, strike=1.30, barrier=0.80
    // spot is well below strike => put is deep ITM.
    // barrier=0.80 is far below spot=1.10 => very unlikely to knock out.
    // We use a moderate vol so the MC path stays active.
    let mut mc_option = FxBarrierOption::builder()
        .id("FXBAR-MC-PUT-BUG".into())
        .strike(1.30)
        .barrier(0.80)
        .rebate_opt(None)
        .option_type(OptionType::Put)
        .barrier_type(BarrierType::DownAndOut)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .monitoring(Monitoring::Discrete {
            observation_dates: vec![as_of, expiry],
        })
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
        .vol_surface_id("EURUSD-VOL".into())
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("mc put option");
    mc_option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

    // Matching continuous-monitoring analytical option.
    let mut analytical_option = FxBarrierOption::builder()
        .id("FXBAR-ANAL-PUT-BUG".into())
        .strike(1.30)
        .barrier(0.80)
        .rebate_opt(None)
        .option_type(OptionType::Put)
        .barrier_type(BarrierType::DownAndOut)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .monitoring(Monitoring::Continuous)
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
        .vol_surface_id("EURUSD-VOL".into())
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("analytical put option");
    analytical_option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.97)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("dom curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.98)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("for curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("EURUSD-VOL")
                .expiries(&[0.25, 0.5, 1.0])
                .secondary_values(&[0.9, 1.1, 1.3])
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .row(&[0.10, 0.10, 0.10])
                .row(&[0.10, 0.10, 0.10])
                .row(&[0.10, 0.10, 0.10])
                .build()
                .expect("vol surface"),
        )
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        );

    use finstack_quant_valuations_core::instruments::Instrument;

    let mc_pv = mc_option
        .value(&market, as_of)
        .expect("MC put price")
        .amount();

    let diagnostic_result = FxBarrierOptionMcPricer::new()
        .price_dyn(&mc_option, &market, as_of)
        .expect("MC diagnostic result");
    let Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(diagnostics)) =
        diagnostic_result.details
    else {
        panic!("MC barrier result must include typed diagnostics");
    };
    assert!(
        diagnostics
            .standard_error
            .expect("sampling error")
            .is_finite()
    );
    assert!(diagnostics.estimator_paths > 0);
    assert!(diagnostics.simulated_paths >= diagnostics.estimator_paths);
    assert_eq!(
        diagnostics.time_grid.first().copied(),
        Some(0.0),
        "time grid must include valuation time"
    );
    assert_eq!(
        diagnostics.time_grid.last().copied(),
        Some(1.002_739_726_027_397_4),
        "time grid must end at contractual maturity"
    );

    use finstack_quant_models::monte_carlo::pricer::path_dependent::{
        SobolConstruction, SobolProfile,
    };
    use finstack_quant_models::monte_carlo::results::Sampling;
    let profile = SobolProfile {
        seed: u64::MAX,
        replicates: 3,
        points_per_replicate: 16,
        construction: SobolConstruction::BrownianBridge,
    };
    let mut config = PathDependentPricerConfig::sobol(profile).unwrap();
    config.steps_per_year = 8.0;
    let qmc = FxBarrierOptionMcPricer { config }
        .price_dyn(&mc_option, &market, as_of)
        .expect("Sobol barrier diagnostics");
    let wire = serde_json::to_string(&qmc).unwrap();
    let restored: finstack_quant_valuations_core::results::ValuationResult =
        serde_json::from_str(&wire).unwrap();
    let Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(details)) =
        restored.details
    else {
        panic!("expected typed Sobol diagnostics");
    };
    assert_eq!(details.seed, profile.seed);
    assert_eq!((details.estimator_paths, details.simulated_paths), (3, 48));
    assert!(details.standard_error.is_none());
    assert!(matches!(details.sampling, Sampling::Sobol {
        profile: used,times,use_parallel:false,replicate_std_dev
    } if used == profile && times == details.time_grid && replicate_std_dev > 0.0));

    let analytical_pv = analytical_option
        .value(&market, as_of)
        .expect("analytical put price")
        .amount();

    // Independent lognormal integral over 0.80 < S(T) < 1.30.
    // The continuous case removes first passages using the reflected log
    // density. Both use 366 ACT/365F days and one-year DFs 0.97 and 0.98.
    // USD 2,000 covers over five standard errors at 100k paths, while
    // the analytic price needs only floating point roundoff.
    assert!(
        (mc_pv - 185_583.642_391_471_28).abs() < 2_000.0,
        "MC {mc_pv}"
    );
    assert!(
        (analytical_pv - 185_291.625_696_736_8).abs() < 1e-6,
        "continuous {analytical_pv}"
    );
}

#[test]
fn mc_inputs_pass_domestic_discount_factor_not_year_fraction() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let mut option = FxBarrierOption::builder()
        .id("FXBAR-MC-DF".into())
        .strike(1.10)
        .barrier(1.30)
        .rebate_opt(None)
        .option_type(OptionType::Call)
        .barrier_type(BarrierType::UpAndOut)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .monitoring(Monitoring::Discrete {
            observation_dates: vec![as_of, expiry],
        })
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
        .vol_surface_id("EURUSD-VOL".into())
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("fx barrier option");
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

    let domestic_df_at_two_years = 0.941_764_533_584_248_7;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, domestic_df_at_two_years)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("dom curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 0.980_198_673_306_755_3)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("for curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("EURUSD-VOL")
                .expiries(&[2.0])
                .secondary_values(&[1.10])
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .row(&[0.12])
                .build()
                .expect("vol surface"),
        )
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        );

    let expected_domestic_df = market
        .get_discount("USD-OIS")
        .expect("dom curve")
        .df_between_dates(as_of, expiry)
        .expect("domestic df");
    let spot = resolve_fx_spot(&option, &market, as_of).expect("spot");
    let discount_factor = collect_fx_barrier_inputs(&option, &market, as_of, spot)
        .expect("inputs")
        .df_domestic;

    assert!(
        (discount_factor - expected_domestic_df).abs() < 1e-12,
        "MC discount factor must be domestic DF {expected_domestic_df}, got {discount_factor}"
    );
}

#[test]
fn knocked_out_fx_barrier_prices_without_vol_surface() {
    let mut inst = FxBarrierOption::example().expect("example");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    inst.expiry = expiry;
    inst.monitoring_start_date = Some(as_of);
    inst.monitoring = Monitoring::Continuous;
    inst.day_count = DayCount::Act365F;
    inst.barrier_type = BarrierType::UpAndOut;
    inst.observed_barrier_breached = Some(true);
    inst.rebate = Some(Money::from((50_000_i64, Currency::USD)));
    inst.rebate_timing = Some(PayoutTiming::AtExpiry);
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;

    let domestic_only = MarketContext::new()
        .insert(
            DiscountCurve::builder(inst.domestic_discount_curve_id.as_str())
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.95)])
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("dom curve"),
        )
        .expect("insert dom curve");

    for result in [
        FxBarrierOptionAnalyticalPricer.price_dyn(&inst, &domestic_only, as_of),
        FxBarrierOptionMcPricer::new().price_dyn(&inst, &domestic_only, as_of),
    ] {
        let pv = result.expect("knocked-out at-expiry rebate").value;
        assert_eq!(pv.currency(), Currency::USD);
        assert!((pv.amount() - 47_500.0).abs() < 1e-8, "pv={}", pv.amount());
    }

    inst.rebate_timing = Some(PayoutTiming::AtHit);
    inst.at_hit_payment = Some(
        finstack_quant_valuations_core::instruments::AtHitPayment::Discharged {
            hit_date: as_of,
            discharge_date: as_of,
        },
    );
    for result in [
        FxBarrierOptionAnalyticalPricer.price_dyn(&inst, &MarketContext::new(), as_of),
        FxBarrierOptionMcPricer::new().price_dyn(&inst, &MarketContext::new(), as_of),
    ] {
        assert_eq!(
            result.expect("knocked-out at-hit rebate").value.amount(),
            0.0
        );
    }

    inst.at_hit_payment = None;
    inst.rebate = None;
    inst.rebate_timing = None;
    for result in [
        FxBarrierOptionAnalyticalPricer.price_dyn(&inst, &MarketContext::new(), as_of),
        FxBarrierOptionMcPricer::new().price_dyn(&inst, &MarketContext::new(), as_of),
    ] {
        assert_eq!(result.expect("knocked-out no rebate").value.amount(), 0.0);
    }
}
