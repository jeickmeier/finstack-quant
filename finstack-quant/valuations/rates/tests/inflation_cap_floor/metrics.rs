//! Metric tests for inflation caps/floors.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, TenorUnit,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{InflationLag, SeriesInterpolation};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::cap_floor::RateOptionType;
use finstack_quant_valuations_rates::inflation_cap_floor::InflationCapFloor;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::inflation::{flat_inflation_curve, simple_index};
use finstack_quant_valuations_test_support::volatility::{
    flat_vol_surface, flat_vol_surface_with_quote_type,
};
use rust_decimal::Decimal;
use time::Month;

fn build_caplet() -> InflationCapFloor {
    let start = Date::from_calendar_date(2026, Month::January, 2).unwrap();
    let end = Date::from_calendar_date(2027, Month::January, 2).unwrap();
    InflationCapFloor::builder()
        .id("INF-CAP-VEGA".into())
        .rate_option_type(RateOptionType::Caplet)
        .notional(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .strike(Decimal::try_from(0.025).expect("valid decimal"))
        .start_date(start)
        .maturity(end)
        .frequency(Tenor::new(1, TenorUnit::Years).expect("valid tenor fixture"))
        .day_count(DayCount::Act365F)
        .stub(StubKind::None)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(None)
        .inflation_index_id(CurveId::new("US-CPI-U"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("US-CPI-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .lag(InflationLag::None)
        .interpolation(SeriesInterpolation::Linear)
        .volatility_expiry(
            finstack_quant_valuations_rates::inflation_cap_floor::InflationVolatilityExpiry::ReferenceDate,
        )
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn build_market(as_of: Date, vol: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.02, DayCount::Act365F))
        .expect("insert market curve")
        .insert(flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.025).unwrap())
        .expect("insert market curve")
        .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
        .insert_surface(flat_vol_surface(
            "US-CPI-VOL",
            &[1.0, 5.0],
            &[0.02, 0.03],
            vol,
            None,
        ))
}

#[test]
fn risk_uses_selected_model_and_declared_bump_units() {
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_valuations_core::pricer::ModelKey;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 02);
    // Independent Bachelier and Black-76 USD references: ACT/365F
    // expiry 2 years, payment January 4, 2027. Offline central shocks
    // of 1 vol point and 1bp inflation. Gamma is USD per decimal rate².
    for (model, quote_type, inflation, strike, sigma, premium, vega, inflation01, gamma) in [
        (
            ModelKey::Normal,
            VolQuoteType::Normal,
            -0.01,
            0.0,
            0.02,
            33_536.394_577_137_966,
            24_971.227_907_053_897,
            173.805_574_810_387_04,
            63_646_115.489_245_854,
        ),
        (
            ModelKey::Black76,
            VolQuoteType::BlackLognormal,
            0.025,
            0.025,
            0.20,
            13_505.167_651_357_726,
            670.763_175_259_006_9,
            267.178_690_575_520_7,
            268_304_330.991_122_7,
        ),
    ] {
        let market = MarketContext::new()
            .insert(flat_discount("USD-OIS", as_of, 0.02, DayCount::Act365F))
            .expect("insert market curve")
            .insert(flat_inflation_curve("US-CPI-U", as_of, 300.0, inflation).unwrap())
            .expect("insert market curve")
            .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
            .insert_surface(flat_vol_surface_with_quote_type(
                "US-CPI-VOL",
                &[1.0, 5.0],
                &[strike],
                sigma,
                quote_type,
                None,
            ));
        let mut option = build_caplet();
        option.strike = Decimal::try_from(strike).unwrap();
        let options = PricingOptions::default().with_model(model);
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::Vega,
                    MetricId::Inflation01,
                    MetricId::InflationConvexity,
                ],
                options,
            )
            .unwrap();
        let price_only = option
            .price_with_metrics(
                &market,
                as_of,
                &[],
                PricingOptions::default().with_model(model),
            )
            .unwrap();
        assert_eq!(result.value, price_only.value);

        assert!(
            (result.value.amount() - premium).abs() < 1e-7,
            "{model:?} premium {:?}",
            result.value
        );
        for (metric, expected) in [
            (MetricId::Vega, vega),
            (MetricId::Inflation01, inflation01),
            (MetricId::InflationConvexity, gamma),
        ] {
            let actual = result.get_measures()[metric.as_str()];
            assert!(
                (actual - expected).abs() < 1e-8 * expected.abs().max(1.0),
                "{model:?} {metric:?}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn risk_retains_custom_registered_pricing_dispatch() {
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_valuations_core::pricer::{
        InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
    };
    use finstack_quant_valuations_core::results::ValuationResult;
    use time::macros::date;

    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    // Observe dispatch without changing inputs, pricing or the returned values.
    struct ObservedPricer {
        production: &'static dyn Pricer,
        raw_calls: Arc<AtomicUsize>,
    }
    impl Pricer for ObservedPricer {
        fn key(&self) -> PricerKey {
            self.production.key()
        }

        fn price_dyn(
            &self,
            instrument: &dyn Instrument,
            market: &MarketContext,
            as_of: Date,
        ) -> Result<ValuationResult, PricingError> {
            self.production.price_dyn(instrument, market, as_of)
        }

        fn price_raw_dyn(
            &self,
            instrument: &dyn Instrument,
            market: &MarketContext,
            as_of: Date,
        ) -> Result<f64, PricingError> {
            self.raw_calls.fetch_add(1, Ordering::Relaxed);
            self.production.price_raw_dyn(instrument, market, as_of)
        }
    }

    let as_of = date!(2025 - 01 - 02);
    let market = build_market(as_of, 0.02).insert_surface(flat_vol_surface_with_quote_type(
        "US-CPI-VOL",
        &[1.0, 5.0],
        &[0.025],
        0.02,
        VolQuoteType::Normal,
        None,
    ));
    let option = build_caplet();
    let pricers = finstack_quant_valuations_rates::RATES.pricers();
    let production = pricers
        .get_pricer(PricerKey::new(
            InstrumentType::InflationCapFloor,
            ModelKey::Normal,
        ))
        .expect("registered Normal pricer");
    let raw_calls = Arc::new(AtomicUsize::new(0));
    let mut registry = pricers.clone();
    registry.replace(ObservedPricer {
        production,
        raw_calls: Arc::clone(&raw_calls),
    });
    // Bachelier ATM references for the same 2y fixing and January 4 payment.
    for (metric, expected) in [
        (MetricId::Vega, 27_100.399_608_074_65_f64),
        (MetricId::Inflation01, 240.171_038_232_052_52),
        (MetricId::InflationConvexity, 67_750_928.444_729_66),
    ] {
        raw_calls.store(0, Ordering::Relaxed);
        let custom = registry
            .price_with_metrics(
                &option,
                ModelKey::Normal,
                &market,
                as_of,
                std::slice::from_ref(&metric),
                PricingOptions::default(),
            )
            .unwrap();
        assert!(
            raw_calls.load(Ordering::Relaxed) > 0,
            "{metric:?} bypassed the registered pricer"
        );
        assert!((custom.value.amount() - 54_200.799_216_149_31).abs() < 1e-7);
        let actual = custom.get_measures()[metric.as_str()];
        assert!((actual - expected).abs() < 1e-7 * expected.abs());
    }
}

/// Vega must be expressed per vol point (per 1% = 0.01 absolute vol change),
/// matching the workspace-wide convention (swaption `VOL_PCT_SCALE`, nominal
/// cap/floor, CMS, fd_greeks). For a flat surface the reference value is the
/// central difference of PV under ±1 vol point, divided by 2 vol points:
/// `(PV(σ+0.01) − PV(σ−0.01)) / 2`.
#[test]
fn vega_is_per_vol_point() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let vol = 0.02;
    let market = build_market(as_of, vol);
    let caplet = build_caplet();

    let result = caplet
        .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
        .unwrap();
    let vega = *result.get_measures().get("vega").unwrap();

    // Offline Black-76 premiums at 1% and 3% lognormal volatility.
    let expected: f64 = 677.436_598_409_654_6;
    assert!(
        (vega - expected).abs() <= 1e-6 * expected.abs().max(1.0),
        "vega must be per vol point: metric={vega}, reference={expected} \
         (a ~100x mismatch means the per-unit-vol scaling regressed)"
    );
}

/// Build a 1Y inflation cap/floor of the given type and strike (otherwise
/// identical to `build_caplet`).
fn build_option(rate_option_type: RateOptionType, strike: f64) -> InflationCapFloor {
    let start = Date::from_calendar_date(2026, Month::January, 2).unwrap();
    let end = Date::from_calendar_date(2027, Month::January, 2).unwrap();
    InflationCapFloor::builder()
        .id("INF-CF".into())
        .rate_option_type(rate_option_type)
        .notional(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .strike(Decimal::try_from(strike).expect("valid decimal"))
        .start_date(start)
        .maturity(end)
        .frequency(Tenor::new(1, TenorUnit::Years).expect("valid tenor fixture"))
        .day_count(DayCount::Act365F)
        .stub(StubKind::None)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(None)
        .inflation_index_id(CurveId::new("US-CPI-U"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("US-CPI-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .lag(InflationLag::None)
        .interpolation(SeriesInterpolation::Linear)
        .volatility_expiry(
            finstack_quant_valuations_rates::inflation_cap_floor::InflationVolatilityExpiry::ReferenceDate,
        )
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

/// `Gamma` is registered but was previously unexercised. A long inflation cap
/// is convex in the underlying inflation rate, so its gamma is positive.
#[test]
fn test_gamma_positive_for_long_cap() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let market = build_market(as_of, 0.02);
    let caplet = build_caplet();

    let gamma = *caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::InflationConvexity],
            PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("inflation_convexity")
        .unwrap();

    assert!(gamma.is_finite(), "gamma should be finite, got {gamma}");
    assert!(
        gamma > 0.0,
        "long cap gamma should be positive, got {gamma}"
    );
}

/// `Dv01` and `BucketedDv01` are registered but were previously unexercised.
/// Both must be finite and the bucketed key-rate DV01s must reconcile with the
/// parallel DV01.
#[test]
fn test_dv01_and_bucketed_dv01_reconcile() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let market = build_market(as_of, 0.02);
    let caplet = build_caplet();

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            PricingOptions::default(),
        )
        .unwrap();
    let dv01 = *result.get_measures().get("dv01").unwrap();
    let bucketed = *result.get_measures().get("bucketed_dv01").unwrap();

    // Parallel one-bp sensitivity on the ACT/365F payment horizon.
    assert!(
        (dv01 - (-0.271_737_416_659_843_47)).abs() < 1e-6,
        "DV01 {dv01}"
    );
    assert!(
        bucketed.is_finite(),
        "BucketedDv01 aggregate should be finite, got {bucketed}"
    );
    assert!(
        (bucketed - dv01).abs() <= 1.0 + 0.05 * dv01.abs(),
        "BucketedDv01 ({bucketed}) should reconcile with parallel DV01 ({dv01})"
    );
}

/// Strike monotonicity: a cap (call on inflation) loses value as its strike
/// rises, while a floor (put on inflation) gains value. A fundamental
/// no-arbitrage property that must hold regardless of the pricing details.
#[test]
fn test_cap_value_falls_and_floor_rises_with_strike() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let market = build_market(as_of, 0.02);

    let cap_low = build_option(RateOptionType::Caplet, 0.02)
        .value(&market, as_of)
        .unwrap()
        .amount();
    let cap_high = build_option(RateOptionType::Caplet, 0.03)
        .value(&market, as_of)
        .unwrap()
        .amount();
    let floor_low = build_option(RateOptionType::Floorlet, 0.02)
        .value(&market, as_of)
        .unwrap()
        .amount();
    let floor_high = build_option(RateOptionType::Floorlet, 0.03)
        .value(&market, as_of)
        .unwrap()
        .amount();

    assert!(
        cap_low > cap_high,
        "cap value should fall as strike rises: K=2% {cap_low}, K=3% {cap_high}"
    );
    assert!(
        floor_high > floor_low,
        "floor value should rise as strike rises: K=2% {floor_low}, K=3% {floor_high}"
    );
}

/// Independent Black-76 premiums for both sides of each parity pair,
/// 2-year maturity with weekend-adjusted payment. Offline premiums retain
/// the same strike spread across volatility scenarios.
#[test]
fn test_cap_floor_parity_strike_difference_is_vol_independent() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    for (vol, strike, cap_ref, floor_ref) in [
        (0.02, 0.02, 24_017.103_823_205_13, 0.0),
        (0.02, 0.03, 3.170_070_953_082_219e-8, 24_017.103_823_236_81),
        (0.05, 0.02, 24_018.759_508_121_77, 1.655_684_916_641_345_4),
        (0.05, 0.03, 14.574_868_438_398_584, 24_031.678_691_643_512),
    ] {
        let market = build_market(as_of, vol);
        for (ty, expected) in [
            (RateOptionType::Caplet, cap_ref),
            (RateOptionType::Floorlet, floor_ref),
        ] {
            let actual = build_option(ty, strike)
                .value(&market, as_of)
                .unwrap()
                .amount();
            assert!(
                (actual - expected).abs() < 1e-6,
                "{ty:?} at strike {strike}, vol {vol}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn vega_uses_implied_vol_override_and_handles_low_vol_surfaces() {
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let market = build_market(as_of, 0.20);
    let mut overridden = build_caplet();
    overridden
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    let override_vega = *overridden
        .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();
    let surface_vega = *build_caplet()
        .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();
    // The same ATM Black-76 sensitivity applies to both quote sources.
    assert!((override_vega - 670.763_175_259_006_9).abs() < 1e-6);
    assert!((surface_vega - 670.763_175_259_006_9).abs() < 1e-6);

    let low_vol_market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.02, DayCount::Act365F))
        .expect("insert market curve")
        .insert(flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.025).unwrap())
        .expect("insert market curve")
        .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
        .insert_surface(flat_vol_surface_with_quote_type(
            "US-CPI-VOL",
            &[1.0, 5.0],
            &[0.025],
            0.005,
            VolQuoteType::Normal,
            None,
        ));
    let low_vol_vega = *build_caplet()
        .price_with_metrics(
            &low_vol_market,
            as_of,
            &[MetricId::Vega],
            PricingOptions::default().with_model(ModelKey::Normal),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();
    assert!(low_vol_vega.is_finite() && low_vol_vega > 0.0);
}

#[test]
fn inflation_cap_floor_schedule_strict_grid_and_vega_boundary() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let market = build_market(as_of, 0.20);
    let option = build_caplet();

    // Faithful raw_cashflow_schedule emits one positive optionlet flow.
    let sched = option
        .raw_cashflow_schedule(&market, as_of)
        .expect("raw_cashflow_schedule must succeed");
    assert_eq!(sched.get_flows().len(), 1);
    assert!(sched.get_flows()[0].get_amount().amount() > 0.0);

    // clamp: false rejects strike outside surface support [0.02, 0.03].
    let mut out_of_grid = option.clone();
    out_of_grid.strike = Decimal::try_from(0.08).unwrap();
    assert!(
        out_of_grid.value(&market, as_of).is_err(),
        "out-of-grid strike must fail with clamp: false"
    );

    // Zero-sigma surface uses forward FD cleanly under Normal model.
    let zero_vol_market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.02, DayCount::Act365F))
        .unwrap()
        .insert(flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.025).unwrap())
        .unwrap()
        .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
        .insert_surface(flat_vol_surface_with_quote_type(
            "US-CPI-VOL",
            &[1.0, 5.0],
            &[0.025],
            0.0,
            VolQuoteType::Normal,
            None,
        ));
    let zero_vega = option
        .price_with_metrics(
            &zero_vol_market,
            as_of,
            &[MetricId::Vega],
            PricingOptions::default().with_model(ModelKey::Normal),
        )
        .expect("zero-sigma boundary uses forward FD")
        .get_measures()["vega"];
    assert!(zero_vega.is_finite() && zero_vega > 0.0);

    // Non-boundary error (out-of-grid strike) propagates unconditionally instead of falling back.
    assert!(
        out_of_grid
            .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
            .is_err(),
        "non-boundary vega error must propagate"
    );
}

#[test]
fn inflation_cap_floor_instrument_cashflows_reconciles_black76_and_normal() {
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let option = build_caplet();

    let black_market = build_market(as_of, 0.20);
    let black_export = instrument_cashflows(&option, &black_market, "2025-01-02", "black76")
        .expect("Black76 export");
    let black_pv = option
        .value(&black_market, as_of)
        .expect("Black76 PV")
        .amount();
    let black_export_pv: f64 = black_export.flows.iter().map(|row| row.pv).sum();
    assert_eq!(black_export.flows.len(), 1);
    assert!((black_export_pv - black_pv).abs() < 1e-6);
    assert!(
        instrument_cashflows(&option, &black_market, "2025-01-02", "normal").is_err(),
        "Normal export must reject a BlackLognormal surface"
    );

    let normal_market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.02, DayCount::Act365F))
        .unwrap()
        .insert(flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.025).unwrap())
        .unwrap()
        .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
        .insert_surface(flat_vol_surface_with_quote_type(
            "US-CPI-VOL",
            &[1.0, 5.0],
            &[0.025],
            0.006,
            VolQuoteType::Normal,
            None,
        ));
    let normal_export = instrument_cashflows(&option, &normal_market, "2025-01-02", "normal")
        .expect("Normal export");
    let normal_pv = option
        .price_with_metrics(
            &normal_market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::Normal),
        )
        .expect("Normal PV")
        .value
        .amount();
    let normal_export_pv: f64 = normal_export.flows.iter().map(|row| row.pv).sum();
    assert_eq!(normal_export.flows.len(), 1);
    assert!((normal_export_pv - normal_pv).abs() < 1e-6);
    assert!(
        instrument_cashflows(&option, &normal_market, "2025-01-02", "black76").is_err(),
        "Black76 export must reject a Normal surface"
    );
}
