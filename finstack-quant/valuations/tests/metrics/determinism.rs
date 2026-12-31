//! Fixed-stream replay for Monte Carlo Greeks. Select GBM explicitly so
//! Asian and lookback options use their simulation routes for both the
//! base price and the requested finite-difference metrics.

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
    use finstack_quant_valuations::instruments::equity::autocallable::{AutocallRow, Autocallable};
    use finstack_quant_valuations::instruments::exotics::asian_option::AsianOption;
    use finstack_quant_valuations::instruments::exotics::barrier_option::BarrierOption;
    use finstack_quant_valuations::instruments::exotics::lookback_option::{
        LookbackOption, LookbackType,
    };
    use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations::metrics::MetricId;
    use finstack_quant_valuations::pricer::{ModelKey, STANDARD};
    use time::macros::date;

    /// 25% flat volatility and 5% continuously compounded rates.
    fn create_mc_market(as_of: Date, spot: f64) -> MarketContext {
        let disc_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            // Offline decimal exponential at -0.05 and -0.10.
            .knots([
                (0.0, 1.0),
                (1.0, 0.951_229_424_500_714),
                (2.0, 0.904_837_418_035_959_5),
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
            .row(&[0.25; 3])
            .row(&[0.25; 3])
            .row(&[0.25; 3])
            .row(&[0.25; 3])
            .build()
            .unwrap();

        MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve")
            .insert_surface(vol_surface)
            .insert_price("SPOT", MarketScalar::unitless(spot).expect("valid scalar"))
    }

    fn simulated_metric(
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metric: &MetricId,
    ) -> f64 {
        let result = STANDARD
            .pricers()
            .price_with_metrics(
                instrument,
                ModelKey::MonteCarloGBM,
                market,
                as_of,
                std::slice::from_ref(metric),
                PricingOptions::default(),
            )
            .expect("GBM pricing and risk");
        let measures = result.get_measures();
        assert_eq!(
            measures["mc_num_paths"],
            match instrument
                .get_instrument_pricing_overrides()
                .and_then(|o| o.model_config.mc_paths)
            {
                Some(count) => count as f64,
                None => 100_000.0,
            }
        );
        assert!(measures["mc_stderr"] > 0.0);
        let value = measures[metric];
        assert!(value.is_finite(), "{metric:?}");
        value
    }

    fn test_metric_determinism(
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metric: MetricId,
        num_runs: usize,
    ) -> f64 {
        let first = simulated_metric(instrument, market, as_of, &metric);
        for i in 1..num_runs {
            let replay = simulated_metric(instrument, market, as_of, &metric);
            assert_eq!(replay.to_bits(), first.to_bits(), "{metric:?} replay {i}");
        }
        first
    }

    /// Lightweight determinism test that runs in normal CI (no slow feature required).
    /// Verifies that MC-based metric calculations are deterministic across runs.
    #[test]
    fn test_basic_mc_determinism_lightweight() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        // Use a simple Asian option configuration for fast execution
        let mut option = AsianOption {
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

        let market = create_mc_market(as_of, 100.0);
        let delta = test_metric_determinism(&option, &market, as_of, MetricId::Delta, 3);
        // `clone_with_crn_seed` preserves a configured MC seed scenario instead
        // of overriding it with "greeks_crn" (so Sobol profiles are never
        // rewritten). A distinct scenario produces its own deterministic stream.
        option
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("independent-delta".into());
        let custom_scenario = test_metric_determinism(&option, &market, as_of, MetricId::Delta, 3);
        assert_ne!(
            custom_scenario, delta,
            "configured mc_seed_scenario must be preserved rather than overridden"
        );
        // Changing the instrument id selects a different CRN stream for both bumps.
        // An analytic fallback would incorrectly leave the Greek invariant.
        option.id = "MC_DETERMINISM_INDEPENDENT".into();
        let other = simulated_metric(&option, &market, as_of, &MetricId::Delta);
        assert_ne!(
            other, custom_scenario,
            "delta must use the instrument's CRN stream"
        );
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

        let market = create_mc_market(as_of, 100.0);
        test_metric_determinism(&option, &market, as_of, MetricId::Delta, 10);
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

        let market = create_mc_market(as_of, 100.0);
        test_metric_determinism(&option, &market, as_of, MetricId::Vega, 10);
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

        let market = create_mc_market(as_of, 100.0);

        // Test all key greeks
        test_metric_determinism(&option, &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(&option, &market, as_of, MetricId::Gamma, 10);
        test_metric_determinism(&option, &market, as_of, MetricId::Vega, 10);
        test_metric_determinism(&option, &market, as_of, MetricId::Dv01, 10);
        test_metric_determinism(&option, &market, as_of, MetricId::Theta, 10);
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

        let market = create_mc_market(as_of, 100.0);
        test_metric_determinism(&option, &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(&option, &market, as_of, MetricId::Vega, 10);
    }

    #[test]
    fn test_lookback_option_delta_vega_deterministic() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let mut option = LookbackOption {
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
            monitoring: finstack_quant_valuations::instruments::Monitoring::Continuous,
        };

        // Ten full replays of both Greeks, each using several parallel
        // chunks on the production daily bridge grid.
        option.instrument_pricing_overrides.model_config.mc_paths = Some(4_096);
        let market = create_mc_market(as_of, 100.0);
        test_metric_determinism(&option, &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(&option, &market, as_of, MetricId::Vega, 10);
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

        let market = create_mc_market(as_of, 100.0);
        test_metric_determinism(&option, &market, as_of, MetricId::Delta, 10);
        test_metric_determinism(&option, &market, as_of, MetricId::Vega, 10);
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
            let market = create_mc_market(as_of, spot);
            let delta = simulated_metric(&option, &market, as_of, &MetricId::Delta);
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
