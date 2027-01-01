use super::*;
use crate::fx_barrier_option::types::{FxBarrierObservation, FxBarrierOption};
use crate::market_inputs::FxSpotBasis;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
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
use finstack_quant_core::types::{BarrierType, PayoutTiming};
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{
    AtHitPayment, Instrument, Monitoring, PaymentDisposition, Position, SettlementType,
};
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
    inst.payment_date = inst.expiry;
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
                    .day_count(DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
                    .interp(InterpStyle::MonotoneConvex)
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
            "expiry-only barrier must equal vanilla within MC uncertainty: actual={}, expected={expected}",
            result.value.amount(),
        );
    }
}

#[test]
fn delivery_lag_physical_knock_in_and_out_match_decision_reference() {
    // Independent FX-BARRIERS decision check #3:
    // Cash FX 1.20, down barrier 1.10, strike 1.21, expiry 0.5 (180 Act360 days),
    // quote/base flat rates 0.04 and 0.015, vol 0.20, EUR 1m notional,
    // expiry-to-delivery quote/base factors 0.995 and 0.998.
    // Transformed strike = 1.206362725451 -> KI = 8,773.779631, KO = 62,349.463866,
    // sum = 71,123.243497.
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let expiry = as_of + time::Duration::days(180);
    let delivery = expiry + time::Duration::days(2);
    let t_exp = DayCount::Act360
        .year_fraction(as_of, expiry, DayCountContext::default())
        .expect("t_exp");
    let t_del = DayCount::Act360
        .year_fraction(as_of, delivery, DayCountContext::default())
        .expect("t_del");
    let df_q_exp = (-0.04_f64 * t_exp).exp();
    let df_b_exp = (-0.015_f64 * t_exp).exp();
    let usd = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (t_exp, df_q_exp), (t_del, df_q_exp * 0.995)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd");
    let eur = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (t_exp, df_b_exp), (t_del, df_b_exp * 0.998)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("eur");
    let market = MarketContext::new()
        .insert(usd)
        .expect("usd")
        .insert(eur)
        .expect("eur")
        .insert_price("EURUSD-SPOT", MarketScalar::unitless(1.20).expect("spot"));

    let make = |barrier_type: BarrierType, position: Position| {
        let mut opt = FxBarrierOption::builder()
            .id("FXBAR-DELIVERY-LAG".into())
            .position(position)
            .spot_basis(FxSpotBasis::Cash)
            .strike(1.21)
            .barrier(1.10)
            .option_type(OptionType::Call)
            .barrier_type(barrier_type)
            .settlement_type(SettlementType::Physical)
            .expiry(expiry)
            .payment_date(delivery)
            .monitoring_start_date(as_of)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act360)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id("USD-OIS".into())
            .foreign_discount_curve_id("EUR-OIS".into())
            .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
            .vol_surface_id("EURUSD-VOL".into())
            .attributes(finstack_quant_core::types::Attributes::new())
            .build()
            .expect("barrier");
        opt.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);
        opt
    };

    let ki = make(BarrierType::DownAndIn, Position::Long)
        .value(&market, as_of)
        .expect("ki")
        .amount();
    let ko = make(BarrierType::DownAndOut, Position::Long)
        .value(&market, as_of)
        .expect("ko")
        .amount();
    let short_ko = make(BarrierType::DownAndOut, Position::Short)
        .value(&market, as_of)
        .expect("short ko")
        .amount();

    assert!((ki - 8_773.779_631).abs() < 1e-4, "ki={ki}");
    assert!((ko - 62_349.463_866).abs() < 1e-4, "ko={ko}");
    assert!(((ki + ko) - 71_123.243_497).abs() < 1e-4, "sum={}", ki + ko);
    assert!((short_ko + ko).abs() < 1e-8);
}

#[test]
fn expired_up_and_in_call_and_down_and_out_put_return_intrinsic() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.option_type = OptionType::Call;
    inst.barrier_type = BarrierType::UpAndIn;
    inst.strike = 1.10;
    inst.barrier = 1.20;
    inst.rebate = None;
    inst.barrier_observation = Some(FxBarrierObservation::breached(
        inst.expiry,
        1.25,
        "WMR-4PM",
        "london",
    ));
    inst.observed_fixing = Some(1.25);
    inst.payment_status = Some(PaymentDisposition::Pending);
    let market = MarketContext::new();

    let pv = inst.value(&market, inst.expiry).expect("expired KI call");
    assert!((pv.amount() - 150_000.0).abs() < 1e-8);

    inst.option_type = OptionType::Put;
    inst.barrier_type = BarrierType::DownAndOut;
    inst.barrier = 0.90;
    inst.barrier_observation = Some(FxBarrierObservation::not_breached(
        inst.expiry,
        "WMR-4PM",
        "london",
    ));
    inst.observed_fixing = Some(1.00);
    let pv_put = inst.value(&market, inst.expiry).expect("expired DO put");
    assert!((pv_put.amount() - 100_000.0).abs() < 1e-8);
}

#[test]
fn processed_knockout_rebate_is_paid_exactly_once_across_expiry() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.barrier_type = BarrierType::UpAndOut;
    let before = inst.expiry - time::Duration::days(1);
    let after = inst.expiry + time::Duration::days(1);
    inst.barrier_observation = Some(FxBarrierObservation::breached(
        before, 1.25, "WMR-4PM", "london",
    ));
    inst.rebate = Some(Money::from((50_000_i64, Currency::USD)));
    inst.rebate_timing = Some(PayoutTiming::AtHit);
    inst.monitoring = Monitoring::Continuous;
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.15);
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
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
    }
    // Discharged at-hit rebate pays 0 across before/expiry/after.
    inst.at_hit_payment = Some(AtHitPayment::Discharged {
        hit_date: before,
        discharge_date: before,
    });
    for as_of in [before, inst.expiry, after] {
        for result in [
            FxBarrierOptionAnalyticalPricer.price_dyn(&inst, &market, as_of),
            FxBarrierOptionMcPricer::new().price_dyn(&inst, &market, as_of),
        ] {
            assert_eq!(result.expect("discharged at-hit").value.amount(), 0.0);
        }
    }

    // Deferred AtExpiry rebate: pending before & on payment_date, 0 once discharged.
    inst.rebate_timing = Some(PayoutTiming::AtExpiry);
    inst.at_hit_payment = None;
    for (as_of, status, expected) in [
        (before, None, 50_000.0),
        (inst.expiry, Some(PaymentDisposition::Pending), 50_000.0),
        (after, Some(PaymentDisposition::Discharged), 0.0),
    ] {
        inst.payment_status = status;
        for result in [
            FxBarrierOptionAnalyticalPricer.price_dyn(&inst, &market, as_of),
            FxBarrierOptionMcPricer::new().price_dyn(&inst, &market, as_of),
        ] {
            let pv = result.expect("deferred hit value").value.amount();
            assert!((pv - expected).abs() < 1e-8);
        }
    }
}

#[test]
fn expired_fx_barrier_requires_observed_state() {
    let mut inst = FxBarrierOption::example().expect("example");
    inst.barrier_observation = None;
    let err = inst
        .value(&MarketContext::new(), inst.expiry)
        .expect_err("missing observed state");
    assert!(
        err.to_string().contains("barrier_observation"),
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
fn expired_analytical_value_only_requires_observed_state_and_payment_status() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let mut option = FxBarrierOption::example().expect("example");
    option.expiry = as_of;
    option.payment_date = as_of;
    option.monitoring = Monitoring::Continuous;
    option.option_type = OptionType::Call;
    option.barrier_type = BarrierType::UpAndIn;
    option.rebate = Some(Money::from((20_000_i64, Currency::USD)));
    option.rebate_timing = Some(PayoutTiming::AtExpiry);
    option.barrier_observation = Some(FxBarrierObservation::not_breached(
        as_of, "WMR-4PM", "london",
    ));
    option.payment_status = Some(PaymentDisposition::Pending);

    let pv = option
        .value(&MarketContext::new(), as_of)
        .expect("expired analytical value");
    assert!((pv.amount() - 20_000.0).abs() < 1e-8);
}

#[test]
fn post_expiry_deferred_rebate_survives_until_payment_date_decision_reference() {
    // FX-BARRIERS decision check #1:
    // Discrete up barrier at 1.25 observes Jan 10 (1.24) and Jan 12 (1.25).
    // First eligible hit is Jan 12 at equality. Unpaid USD 20,000 rebate due Jan 13
    // has PV USD 19,940 at DF 0.997.
    let jan10 = Date::from_calendar_date(2025, Month::January, 10).expect("date");
    let jan12 = Date::from_calendar_date(2025, Month::January, 12).expect("date");
    let jan13 = Date::from_calendar_date(2025, Month::January, 13).expect("date");
    let dt = DayCount::Act365F
        .year_fraction(jan12, jan13, DayCountContext::default())
        .expect("dt");
    let usd = DiscountCurve::builder("USD-OIS")
        .base_date(jan12)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (dt, 0.997), (1.0, 0.96)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd");
    let market = MarketContext::new().insert(usd).expect("usd");

    let mut opt = FxBarrierOption::example().expect("example");
    opt.barrier = 1.25;
    opt.barrier_type = BarrierType::UpAndOut;
    opt.monitoring_start_date = Some(jan10);
    opt.monitoring = Monitoring::Discrete {
        observation_dates: vec![jan10, jan12],
    };
    opt.expiry = jan12;
    opt.payment_date = jan13;
    opt.rebate = Some(Money::from((20_000_i64, Currency::USD)));
    opt.rebate_timing = Some(PayoutTiming::AtExpiry);
    opt.barrier_observation = Some(FxBarrierObservation::breached(
        jan12, 1.25, "WMR-4PM", "london",
    ));

    let pv = opt.value(&market, jan12).expect("deferred rebate pv");
    assert!((pv.amount() - 19_940.0).abs() < 1e-8, "pv={}", pv.amount());
}

#[test]
fn analytical_pricer_handles_zero_vol_knock_in_rebate_end_to_end() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let mut option = FxBarrierOption::builder()
        .id("FXBAR-ZERO-VOL-UPIN".into())
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .strike(1.10)
        .barrier(1.20)
        .rebate(Money::from((20_000_i64, Currency::USD)))
        .rebate_timing(PayoutTiming::AtExpiry)
        .option_type(OptionType::Call)
        .barrier_type(BarrierType::UpAndIn)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .payment_date(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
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
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("dom curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::MonotoneConvex)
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
    assert!((pv.amount() - 20_000.0).abs() < 1e-8);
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
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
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
            .payment_date(expiry)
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

    assert!((base_pv.amount() - 2_017.157_559_426_988_7).abs() < 0.01);
    assert!((rebate_pv.amount() - 13_300.528_036_287_504).abs() < 0.01);
    assert!((rebate_pv.amount() - base_pv.amount() - 11_283.370_476_860_515).abs() < 0.02);
}

#[test]
fn validation_rejects_currency_mismatch_and_invalid_numeric_fields() {
    let mut mismatched = FxBarrierOption::example().expect("example");
    mismatched.notional = Money::from((1_000_000_i64, Currency::USD));
    assert!(mismatched.validate().is_err());

    let mut bad_strike = FxBarrierOption::example().expect("example");
    bad_strike.strike = 0.0;
    assert!(bad_strike.validate().is_err());

    let mut bad_barrier = FxBarrierOption::example().expect("example");
    bad_barrier.barrier = f64::NAN;
    assert!(bad_barrier.validate().is_err());

    let mut bad_notional = FxBarrierOption::example().expect("example");
    bad_notional.notional = Money::from((0_i64, Currency::EUR));
    assert!(bad_notional.validate().is_err());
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

#[test]
fn mc_barrier_put_honours_option_type() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let mut mc_option = FxBarrierOption::builder()
        .id("FXBAR-MC-PUT-BUG".into())
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .strike(1.30)
        .barrier(0.80)
        .rebate_opt(None)
        .option_type(OptionType::Put)
        .barrier_type(BarrierType::DownAndOut)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .payment_date(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(DayCount::Act365F)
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

    let mut analytical_option = FxBarrierOption::builder()
        .id("FXBAR-ANAL-PUT-BUG".into())
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .strike(1.30)
        .barrier(0.80)
        .rebate_opt(None)
        .option_type(OptionType::Put)
        .barrier_type(BarrierType::DownAndOut)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .payment_date(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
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
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("dom curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.98)])
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::MonotoneConvex)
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

    let mc_pv = mc_option
        .value(&market, as_of)
        .expect("MC put price")
        .amount();
    let analytical_pv = analytical_option
        .value(&market, as_of)
        .expect("analytical put price")
        .amount();

    assert!((mc_pv - 185_583.642_391_471_28).abs() < 2_000.0);
    assert!((analytical_pv - 185_291.625_696_736_8).abs() < 1e-6);
}

#[test]
fn mc_inputs_pass_domestic_discount_factor_not_year_fraction() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let mut option = FxBarrierOption::builder()
        .id("FXBAR-MC-DF".into())
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .strike(1.10)
        .barrier(1.30)
        .rebate_opt(None)
        .option_type(OptionType::Call)
        .barrier_type(BarrierType::UpAndOut)
        .monitoring_start_date(as_of)
        .expiry(expiry)
        .payment_date(expiry)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(DayCount::Act365F)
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
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("dom curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 0.980_198_673_306_755_3)])
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::MonotoneConvex)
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

    assert!((discount_factor - expected_domestic_df).abs() < 1e-12);
}

#[test]
fn knocked_out_fx_barrier_prices_without_vol_surface() {
    let mut inst = FxBarrierOption::example().expect("example");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    inst.expiry = expiry;
    inst.payment_date = expiry;
    inst.monitoring_start_date = Some(as_of);
    inst.monitoring = Monitoring::Continuous;
    inst.day_count = DayCount::Act365F;
    inst.barrier_type = BarrierType::UpAndOut;
    inst.barrier_observation = Some(FxBarrierObservation::breached(
        as_of, 1.25, "WMR-4PM", "london",
    ));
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
        assert!((pv.amount() - 47_500.0).abs() < 1e-8);
    }

    inst.rebate_timing = Some(PayoutTiming::AtHit);
    inst.at_hit_payment = Some(AtHitPayment::Discharged {
        hit_date: as_of,
        discharge_date: as_of,
    });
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
