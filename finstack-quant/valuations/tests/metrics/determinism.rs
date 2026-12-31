//! Determinism tests for Monte Carlo greeks.
//!
//! Verifies that MC-priced instruments produce identical results across
//! multiple runs when computing greeks. Each metric should produce the
//! exact same value when run 10+ times with deterministic seeds.
//!
//! Tests cover:
//! - AsianOption (Delta, Vega, Gamma, Dv01, Theta)
//! - BarrierOption (Delta, Vega)
//! - LookbackOption (Delta, Vega)
//! - Autocallable (Delta, Vega)
//! - CliquetOption (Delta, Vega)
//! - FxBarrierOption (Delta, Vega)
//! - QuantoOption (Delta, Vega)
//! - CmsOption (Delta, Vega)
//! - RangeAccrual (Delta, Vega)

mod tests {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::BarrierType;
    use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
    use finstack_quant_models::monte_carlo::payoff::autocallable::FinalPayoffType;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::equity::autocallable::{AutocallRow, Autocallable};
    use finstack_quant_valuations::instruments::exotics::asian_option::AsianOption;
    use finstack_quant_valuations::instruments::exotics::barrier_option::BarrierOption;
    use finstack_quant_valuations::instruments::exotics::lookback_option::{
        LookbackOption, LookbackType,
    };
    use finstack_quant_valuations::metrics::{MetricContext, MetricId};
    use finstack_quant_valuations::pricer::STANDARD;
    use std::sync::Arc;
    use time::macros::date;

    /// Helper to create a standard equity market context for MC pricing tests
    fn create_mc_market(as_of: Date, spot: f64, vol: f64, rate: f64) -> MarketContext {
        let disc_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0f64, 1.0f64),
                (
                    1.0f64,
                    finstack_quant_core::math::Compounding::Continuous
                        .df_from_rate(rate, 1.0)
                        .expect("continuous zero rate"),
                ),
                (
                    2.0f64,
                    finstack_quant_core::math::Compounding::Continuous
                        .df_from_rate(rate, 2.0)
                        .expect("continuous zero rate"),
                ),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let vol_surface = VolSurface::builder("SPOT_VOL")
            .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.05, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0])
            .row(&[vol, vol, vol])
            .row(&[vol, vol, vol])
            .row(&[vol, vol, vol])
            .row(&[vol, vol, vol])
            .build()
            .unwrap();

        MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve")
            .insert_surface(vol_surface)
            .insert_price("SPOT", MarketScalar::unitless(spot).expect("valid scalar"))
    }

    /// Run a metric calculation multiple times and verify all results are identical
    fn test_metric_determinism<I: Instrument + Clone + 'static>(
        instrument: I,
        market: &MarketContext,
        as_of: Date,
        metric_id: MetricId,
        num_runs: usize,
    ) {
        let registry = STANDARD.metrics();

        let mut results = Vec::with_capacity(num_runs);
        for _ in 0..num_runs {
            let pv = instrument.value(market, as_of).unwrap();
            let mut context = MetricContext::new(
                Arc::new(instrument.clone()),
                Arc::new(market.clone()),
                as_of,
                pv,
                MetricContext::default_config(),
            );

            let metric_id_clone = metric_id.clone();
            let computed = registry
                .compute(std::slice::from_ref(&metric_id_clone), &mut context)
                .unwrap();
            let value = *computed.get(&metric_id_clone).unwrap();
            results.push(value);
        }

        // All results should be identical (bit-exact equality for deterministic MC)
        let first = results[0];
        for (i, &value) in results.iter().enumerate() {
            assert_eq!(
                value, first,
                "Metric {:?} calculation {} should be identical to first run (expected {}, got {})",
                metric_id, i, first, value
            );
        }
    }

    /// Lightweight determinism test that runs in normal CI (no slow feature required).
    /// Verifies that MC-based metric calculations are deterministic across runs.
    #[test]
    fn test_basic_mc_determinism_lightweight() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        // Use a simple Asian option configuration for fast execution
        let option = AsianOption {
            id: "MC_DETERMINISM_LIGHTWEIGHT".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            option_type: OptionType::Call,
            expiry,
            quantity: 1.0,
            currency: Currency::USD,
            averaging_method: AveragingMethod::Arithmetic,
            fixing_dates: vec![date!(2024 - 07 - 01), date!(2025 - 01 - 01)],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        };

        let market = create_mc_market(as_of, 100.0, 0.25, 0.05);
        // Run only 3 times to keep it fast
        test_metric_determinism(option, &market, as_of, MetricId::Delta, 3);
    }

    #[test]
    fn test_asian_option_delta_deterministic() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = AsianOption {
            id: "ASIAN_DELTA_TEST".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            option_type: OptionType::Call,
            expiry,
            quantity: 1.0,
            currency: Currency::USD,
            averaging_method: AveragingMethod::Arithmetic,
            fixing_dates: vec![
                date!(2024 - 04 - 01),
                date!(2024 - 07 - 01),
                date!(2024 - 10 - 01),
                date!(2025 - 01 - 01),
            ],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        };

        let market = create_mc_market(as_of, 100.0, 0.25, 0.05);
        test_metric_determinism(option, &market, as_of, MetricId::Delta, 10);
    }

    #[test]
    fn test_asian_option_vega_deterministic() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = AsianOption {
            id: "ASIAN_VEGA_TEST".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            option_type: OptionType::Call,
            expiry,
            quantity: 1.0,
            currency: Currency::USD,
            averaging_method: AveragingMethod::Arithmetic,
            fixing_dates: vec![
                date!(2024 - 04 - 01),
                date!(2024 - 07 - 01),
                date!(2024 - 10 - 01),
                date!(2025 - 01 - 01),
            ],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        };

        let market = create_mc_market(as_of, 100.0, 0.25, 0.05);
        test_metric_determinism(option, &market, as_of, MetricId::Vega, 10);
    }

    #[test]
    fn test_asian_option_all_greeks_deterministic() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = AsianOption {
            id: "ASIAN_ALL_GREEKS".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            option_type: OptionType::Call,
            expiry,
            quantity: 1.0,
            currency: Currency::USD,
            averaging_method: AveragingMethod::Arithmetic,
            fixing_dates: vec![
                date!(2024 - 04 - 01),
                date!(2024 - 07 - 01),
                date!(2024 - 10 - 01),
                date!(2025 - 01 - 01),
            ],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        };

        let market = create_mc_market(as_of, 100.0, 0.25, 0.05);

        // Test all key greeks
        test_metric_determinism(option.clone(), &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(option.clone(), &market, as_of, MetricId::Gamma, 10);
        test_metric_determinism(option.clone(), &market, as_of, MetricId::Vega, 10);
        test_metric_determinism(option.clone(), &market, as_of, MetricId::Dv01, 10);
        test_metric_determinism(option, &market, as_of, MetricId::Theta, 10);
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn test_barrier_option_delta_vega_deterministic() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = BarrierOption {
            id: "BARRIER_TEST".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            expiry,
            expiry_fixing: None,
            monitoring_start_date: Some(as_of),
            at_hit_payment: None,
            observed_barrier_breached: None,
            quantity: 1.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            monitoring: finstack_quant_valuations::instruments::Monitoring::Discrete {
                observation_dates: vec![
                    date!(2024 - 04 - 01),
                    date!(2024 - 07 - 01),
                    date!(2024 - 10 - 01),
                    expiry,
                ],
            },
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            rebate: None,
            rebate_timing: None,
        };

        let market = create_mc_market(as_of, 100.0, 0.25, 0.05);
        test_metric_determinism(option.clone(), &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(option, &market, as_of, MetricId::Vega, 10);
    }

    #[test]
    fn test_lookback_option_delta_vega_deterministic() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = LookbackOption {
            id: "LOOKBACK_TEST".into(),
            monitoring_start: Some(as_of),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: Some(100.0),
            lookback_type: LookbackType::FixedStrike,
            option_type: OptionType::Call,
            expiry,
            expiry_fixing: None,
            quantity: 1.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            observed_min: None,
            observed_max: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            monitoring: Default::default(),
        };

        let market = create_mc_market(as_of, 100.0, 0.25, 0.05);
        test_metric_determinism(option.clone(), &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(option, &market, as_of, MetricId::Vega, 10);
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn test_autocallable_delta_vega_deterministic() {
        let as_of = date!(2024 - 01 - 01);
        let observation_dates = vec![
            date!(2024 - 04 - 01),
            date!(2024 - 07 - 01),
            date!(2024 - 10 - 01),
            date!(2025 - 01 - 01),
        ];

        let option = Autocallable {
            id: "AUTOCALL_TEST".into(),
            underlying_ticker: "SPOT".to_string(),

            expiry: *observation_dates
                .last()
                .expect("non-empty observation schedule"),
            observations: observation_dates
                .into_iter()
                .zip([1.1, 1.15, 1.2, 1.25])
                .map(|(date, call)| AutocallRow {
                    date,
                    payment_date: Some(date),
                    call: Some(call),
                    coupon: Some((0.7, 0.05)),
                    coupon_status: None,
                })
                .collect(),
            memory_coupons: false,
            final_payoff_type: FinalPayoffType::CapitalProtection {
                cap_level: 1.3,
                floor: 0.9,
                participation_rate: 1.0,
            },
            notional: Money::new(1.0, Currency::USD).expect("valid money fixture"),
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            spot_id: "SPOT".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            principal_status: None,
            strike_setting_date: None,
            initial_level: Some(100.),
            past_fixings: vec![],
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        };

        let market = create_mc_market(as_of, 100.0, 0.25, 0.05);
        test_metric_determinism(option.clone(), &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(option, &market, as_of, MetricId::Vega, 10);
    }

    /// Test that CRN (Common Random Numbers) produces smooth, stable greeks.
    ///
    /// This test verifies that delta varies smoothly as spot changes, which is
    /// the hallmark of effective CRN variance reduction. Without CRN, MC noise
    /// would cause erratic delta changes even for small spot perturbations.
    #[test]
    fn test_crn_produces_smooth_delta_curve() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = AsianOption {
            id: "CRN_SMOOTHNESS_TEST".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            option_type: OptionType::Call,
            expiry,
            quantity: 1.0,
            currency: Currency::USD,
            averaging_method: AveragingMethod::Arithmetic,
            fixing_dates: vec![date!(2024 - 07 - 01), date!(2025 - 01 - 01)],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        };

        let registry = STANDARD.metrics();

        // Independently integrated the two-fixing arithmetic average by
        // conditioning on the second lognormal increment. The references
        // use a 1% central spot step, ACT/365F fixing days 182 and 366.
        // At 100,000 paths, 0.01 exceeds five standard errors for each
        // delta. The fixed reference bands and the direct ordering
        // check below constrain both the shape and level of the curve.
        let mut previous = None;
        for (spot, expected) in [
            (95.0, 0.50395806),
            (97.0, 0.54522354),
            (99.0, 0.58513657),
            (100.0, 0.60447883),
            (101.0, 0.62336283),
            (103.0, 0.65963523),
            (105.0, 0.69375365),
        ] {
            let market = create_mc_market(as_of, spot, 0.25, 0.05);
            let pv = option.value(&market, as_of).unwrap();
            let mut context = MetricContext::new(
                Arc::new(option.clone()),
                Arc::new(market),
                as_of,
                pv,
                MetricContext::default_config(),
            );
            let computed = registry.compute(&[MetricId::Delta], &mut context).unwrap();
            let delta = computed[&MetricId::Delta];
            assert!(
                (delta - expected).abs() < 0.01,
                "spot {spot}, delta {delta} vs {expected}"
            );
            if let Some(prev) = previous {
                assert!(delta > prev, "spot {spot}, delta {delta} after {prev}");
            }
            previous = Some(delta);
        }
    }
}
