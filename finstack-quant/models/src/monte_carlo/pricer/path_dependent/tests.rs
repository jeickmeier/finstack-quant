use super::asian::AsianMcSettings;
use super::config::*;
use super::pricer::*;
use super::sobol_bridge::*;
use crate::monte_carlo::payoff::asian::AsianFixing;

fn sobol_config(
    num_paths: usize,
    seed: u64,
    construction: SobolConstruction,
) -> PathDependentPricerConfig {
    PathDependentPricerConfig::sobol(SobolProfile {
        seed,
        construction,
        replicates: 2,
        points_per_replicate: num_paths / 2,
    })
    .expect("dyadic Sobol fixture")
}

mod unit_tests {
    use super::{
        AsianFixing, AsianMcSettings, PathDependentPricer, PathDependentPricerConfig,
        SobolConstruction, SobolProfile, sobol_config,
    };
    use crate::monte_carlo::simulate::TimeGridSpec;
    use crate::types::OptionMarketParams;

    fn daily_asian(num_steps: usize) -> AsianMcSettings {
        AsianMcSettings {
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps,
            },
            averaging: AveragingMethod::Arithmetic,
            fixings: (1..=num_steps)
                .map(|step| AsianFixing {
                    step,
                    multiplier: 1.0,
                })
                .collect(),
            history: vec![],
        }
    }

    fn call_market() -> OptionMarketParams {
        OptionMarketParams {
            spot: 100.0,
            strike: 90.0,
            rate: 0.0,
            dividend_yield: 0.0,
            volatility: 0.2,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        }
    }

    #[test]
    fn asian_preserves_historical_cancellation_and_equal_geometric_fixings() {
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(2).with_parallel(false));
        let mut market = call_market();
        market.volatility = 0.;
        market.strike = 0.2;
        let mut settings = daily_asian(1);
        settings.fixings.clear();
        for history in [vec![1e16, 1., -1e16], vec![1e16, -1e16, 1.]] {
            settings.history = history;
            let price = pricer
                .price_asian(&market, &settings, None)
                .unwrap()
                .estimate;
            assert!((price.mean.amount() - (1. / 3. - 0.2)).abs() < 1e-15);
        }
        market.strike = 1e16;
        market.spot = market.strike;
        settings = daily_asian(1);
        settings.averaging = AveragingMethod::Geometric;
        for observed in [0, 1, 2] {
            settings.history = vec![market.spot; observed];
            for direction in [OptionType::Call, OptionType::Put] {
                market.option_type = direction;
                let price = pricer
                    .price_asian(&market, &settings, None)
                    .unwrap()
                    .estimate;
                assert_eq!(price.mean.amount(), 0.0);
            }
        }
        settings.fixings.clear();
        market.option_type = OptionType::Call;
        market.strike = market.spot.next_down();
        let price = pricer
            .price_asian(&market, &settings, None)
            .unwrap()
            .estimate;
        assert_eq!(price.mean.amount(), market.spot - market.strike);
    }

    #[test]
    fn explicit_asian_schedule_keeps_history_ties_and_non_fixing_grid_nodes() {
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(64).with_parallel(false));
        let mut market = call_market();
        market.volatility = 0.0;
        let mut settings = AsianMcSettings {
            time_grid: TimeGridSpec::Times {
                times: vec![0.0, 0.2, 0.7, 1.0],
            },
            averaging: AveragingMethod::Arithmetic,
            fixings: vec![
                AsianFixing {
                    step: 1,
                    multiplier: 2.0,
                },
                AsianFixing {
                    step: 1,
                    multiplier: 0.5,
                },
            ],
            history: vec![80.0],
        };
        let arithmetic = pricer
            .price_asian(&market, &settings, None)
            .unwrap()
            .estimate;
        assert_eq!(arithmetic.mean.amount(), 20.0);
        assert_eq!(arithmetic.stderr, Some(0.0));
        assert!(
            pricer
                .price_with_lrm_greeks(&market, &settings, None)
                .is_err()
        );
        settings.averaging = AveragingMethod::Geometric;
        let geometric = pricer
            .price_asian(&market, &settings, None)
            .unwrap()
            .estimate;
        assert!((geometric.mean.amount() - (800_000_f64.cbrt() - 90.0)).abs() < 1e-10);
        market.volatility = 0.25;
        for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
            settings.averaging = averaging;
            let price = pricer
                .price_asian(&market, &settings, None)
                .unwrap()
                .estimate;
            let greeks = pricer
                .price_with_lrm_greeks(&market, &settings, None)
                .unwrap();
            assert_eq!(price.mean, greeks.price.mean);
            assert_eq!(price.stderr, greeks.price.stderr);
        }
        settings.fixings.clear();
        settings.history = vec![115.0];
        assert_eq!(
            pricer
                .price_asian(&market, &settings, None)
                .unwrap()
                .estimate
                .mean
                .amount()
                .round(),
            25.0
        );
        assert!(
            pricer
                .price_with_lrm_greeks(&market, &settings, None)
                .is_err()
        );
        settings.fixings.push(AsianFixing {
            step: 0,
            multiplier: 1.0,
        });
        assert!(pricer.price_asian(&market, &settings, None).is_ok());
        assert!(
            pricer
                .price_with_lrm_greeks(&market, &settings, None)
                .is_err()
        );
    }

    #[test]
    fn asian_pricing_distinguishes_oversized_sums_from_unrepresentable_averages() {
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(2).with_parallel(false));
        let mut market = call_market();
        market.volatility = 0.0;
        let mut settings = daily_asian(2);
        settings.fixings[0].multiplier = 1e308;
        assert!(pricer.price_asian(&market, &settings, None).is_err());

        // Both products equal 1e308. Only their sum is outside binary64.
        market.option_type = OptionType::Put;
        settings.fixings[0].multiplier = 1e306;
        settings.fixings[1].multiplier = 1e306;
        let put = pricer
            .price_asian(&market, &settings, None)
            .unwrap()
            .estimate;
        assert_eq!(put.mean.amount(), 0.);

        // A geometric sum of logs can be finite while the average overflows.
        settings.averaging = AveragingMethod::Geometric;
        settings.fixings[0].multiplier = 1e308;
        settings.fixings[1].multiplier = 1e308;
        assert!(pricer.price_asian(&market, &settings, None).is_err());
        settings.history.push(0.0);
        let zero_product = pricer
            .price_asian(&market, &settings, None)
            .unwrap()
            .estimate;
        assert_eq!(zero_product.mean.amount(), market.strike);
    }

    #[test]
    fn both_asian_routes_reject_invalid_markets_and_unbound_fixings() {
        let pricer = PathDependentPricer::new(PathDependentPricerConfig::new(8));
        let market = call_market();
        let reject = |m: &OptionMarketParams, s: &AsianMcSettings| {
            assert!(pricer.price_asian(m, s, None).is_err());
            assert!(pricer.price_with_lrm_greeks(m, s, None).is_err());
        };
        let mut settings = daily_asian(2);
        reject(
            &OptionMarketParams {
                strike: -1.0,
                ..market
            },
            &settings,
        );
        reject(
            &OptionMarketParams {
                spot: 0.0,
                ..market
            },
            &settings,
        );
        reject(
            &OptionMarketParams {
                time_to_expiry: 0.5,
                ..market
            },
            &settings,
        );
        settings.fixings.reverse();
        reject(&market, &settings);
        settings.fixings.reverse();
        settings.fixings[1].step = 3;
        reject(&market, &settings);
        settings.fixings[1].step = 2;
        settings.fixings[0].multiplier = 0.0;
        reject(&market, &settings);
        settings.fixings.clear();
        reject(&market, &settings);
        settings.history.push(f64::NAN);
        reject(&market, &settings);
    }

    #[test]
    fn philox_rejects_oversized_grids_before_allocating_knots() {
        for (min_steps, steps_per_year) in
            [(100_000_000, 1.0), (1, 100_000_000.0), (usize::MAX, 1.0)]
        {
            let config = PathDependentPricerConfig {
                min_steps,
                steps_per_year,
                ..PathDependentPricerConfig::new(2)
            };
            let error = config.build_time_grid(1.0, &[]).unwrap_err();
            assert!(error.to_string().contains("grid storage"));
        }
        let config = PathDependentPricerConfig {
            min_steps: 31_999_999,
            ..PathDependentPricerConfig::new(2)
        };
        assert!(config.build_time_grid(1.0, &[0.5]).is_err());
        let small = PathDependentPricerConfig::new(2);
        let grid = small.build_time_grid(1.0, &[0.511, 0.511]).unwrap();
        assert!(grid.get_index(0.511).is_ok());
    }

    #[test]
    fn oversized_chunk_tables_and_sobol_dimensions_are_rejected_before_simulation() {
        let mut config = PathDependentPricerConfig::new(10_000_000).with_parallel(true);
        config.chunk_size = 1;
        let pricer = PathDependentPricer::new(config);
        let market = call_market();
        let settings = daily_asian(1);
        #[cfg(not(target_arch = "wasm32"))]
        assert!(
            pricer
                .price_asian(&market, &settings, None)
                .unwrap_err()
                .to_string()
                .contains("storage")
        );
        assert!(
            pricer
                .price_with_lrm_greeks(&market, &settings, None)
                .unwrap_err()
                .to_string()
                .contains("storage")
        );

        let sobol = PathDependentPricer::new(sobol_config(8, 1, SobolConstruction::Chronological));
        let settings = AsianMcSettings {
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: usize::MAX,
            },
            ..settings
        };
        assert!(
            sobol
                .price_asian(&market, &settings, None)
                .unwrap_err()
                .to_string()
                .contains("Sobol dimension")
        );
    }

    #[test]
    fn paired_asian_scores_replay_the_same_discounted_price_as_plain_pricing() {
        let mut market = call_market();
        market.rate = 0.035;
        let settings = daily_asian(7);
        let config = PathDependentPricerConfig::new(1123)
            .with_seed(13)
            .with_antithetic(true);
        let pricer = PathDependentPricer::new(config);
        let price = pricer
            .price_asian(&market, &settings, None)
            .unwrap()
            .estimate;
        let scored = pricer
            .price_with_lrm_greeks(&market, &settings, None)
            .unwrap()
            .price;
        assert_eq!(
            price.mean.amount().to_bits(),
            scored.mean.amount().to_bits()
        );
        assert_eq!(
            price.stderr.expect("Philox standard error").to_bits(),
            scored.stderr.expect("Philox standard error").to_bits()
        );
    }

    #[test]
    fn paired_scores_average_complete_leg_contributions_before_statistics() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;
        use finstack_quant_core::math::stats::OnlineStats;
        let config = PathDependentPricerConfig::new(32)
            .with_seed(31)
            .with_antithetic(true)
            .with_parallel(false);
        let result = PathDependentPricer::new(config)
            .price_with_lrm_greeks(&call_market(), &daily_asian(1), None)
            .unwrap();
        let mut price = OnlineStats::new();
        let mut delta = OnlineStats::new();
        let mut vega = OnlineStats::new();
        let rng = PhiloxRng::new(31);
        for group in 0..32 {
            let mut z = [0.0];
            rng.substream(group).fill_std_normals(&mut z).unwrap();
            let leg = |shock: f64| {
                let pv = (100.0 * (-0.02 + 0.2 * shock).exp() - 90.0).max(0.0);
                (
                    pv,
                    pv * shock / 20.0,
                    pv * ((shock * shock - 1.0) / 0.2 - shock) * 0.01,
                )
            };
            let (a, b, c) = leg(z[0]);
            let (x, y, w) = leg(-z[0]);
            price.update((a + x) / 2.0).unwrap();
            delta.update((b + y) / 2.0).unwrap();
            vega.update((c + w) / 2.0).unwrap();
        }
        for (mean, stderr, n, paths, stats) in [
            (
                result.price.mean.amount(),
                result.price.stderr.expect("Philox standard error"),
                result.price.num_paths,
                result.price.num_simulated_paths,
                price,
            ),
            (
                result.delta.mean,
                result.delta.stderr,
                result.delta.num_paths,
                result.delta.num_simulated_paths,
                delta,
            ),
            (
                result.vega.mean,
                result.vega.stderr,
                result.vega.num_paths,
                result.vega.num_simulated_paths,
                vega,
            ),
        ] {
            assert_eq!((n, paths), (32, 64));
            assert!((mean - stats.get_mean().unwrap().unwrap()).abs() < 1e-11);
            assert!((stderr - stats.get_stderr().unwrap().unwrap()).abs() < 1e-11);
        }
    }

    #[test]
    fn bridge_keeps_standardized_increments_when_levels_round_together() {
        use finstack_quant_core::math::time_grid::TimeGrid;
        let eta = f64::from_bits(1);
        let one_step = super::SobolBridge::new(&TimeGrid::from_times(vec![0.0, eta]).unwrap());
        let mut single = [0.0];
        for shock in [eta, -eta, 0.0] {
            one_step.fill(&[shock], &mut single).unwrap();
            assert_eq!(single[0], shock);
        }

        let two_steps =
            super::SobolBridge::new(&TimeGrid::from_times(vec![0.0, eta, 2.0 * eta]).unwrap());
        let mut pair = [0.0; 2];
        for (shocks, expected) in [
            ([0.0, eta], [eta, -eta]),
            ([eta, eta], [eta, 0.0]),
            ([0.0, 0.0], [0.0, 0.0]),
        ] {
            two_steps.fill(&shocks, &mut pair).unwrap();
            assert_eq!(pair, expected);
        }

        // A unit terminal shock on this irregular grid gives a midpoint
        // level of eta/2, rounding to zero, and a standard shock of sqrt(eta)/2.
        let irregular = TimeGrid::from_times(vec![0.0, eta, 4.0]).unwrap();
        super::SobolBridge::new(&irregular)
            .fill(&[1.0, 0.0], &mut pair)
            .unwrap();
        assert_eq!(pair, [eta.sqrt() / 2.0, 1.0]);

        // The first two positive-time levels both round to 2. The second
        // interval still has a representable standardized innovation.
        let grid = TimeGrid::from_times(vec![0.0, 1.0, 1.0_f64.next_up(), 4.0]).unwrap();
        let mut increments = [0.0; 3];
        super::SobolBridge::new(&grid)
            .fill(&[1.0, 1.5 / 0.75_f64.sqrt(), 1e-10], &mut increments)
            .unwrap();
        assert!((increments[1] - 1e-10).abs() <= 5e-24);
    }

    #[test]
    fn bridge_splits_actual_intervals_in_depth_first_order() {
        use finstack_quant_core::math::time_grid::TimeGrid;
        let grid = TimeGrid::from_times(vec![0.0, 1.0, 2.0, 5.0, 6.0]).unwrap();
        let mut out = [0.0; 4];
        let bridge = super::SobolBridge::new(&grid);
        bridge.fill(&[0.0, 0.0, 1.0, 2.0], &mut out).unwrap();
        let left = 1.0 / 2.0_f64.sqrt();
        assert_eq!(out, [left, -left, 1.0, -3.0_f64.sqrt()]);
        let equal_steps = TimeGrid::from_times(vec![0.0, 1.0, 2.0]).unwrap();
        assert!(
            super::SobolBridge::new(&equal_steps)
                .fill(&[f64::MAX, f64::MAX], &mut out[..2])
                .is_err()
        );
    }

    #[test]
    fn incomplete_sobol_path_draw_preserves_the_adapter_cursor() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let mut stream = super::SobolPathStream::new(&[1.0, -1.5], PhiloxRng::new(42));
        let mut output = [99.0; 3];
        assert!(stream.fill_std_normals(&mut output).is_err());
        assert_eq!(output, [99.0; 3]);
        assert!(stream.finish().is_err());
        stream.fill_std_normals(&mut output[..2]).unwrap();
        assert_eq!(&output[..2], &[1.0, -1.5]);
        stream.finish().unwrap();
    }

    #[test]
    fn test_validate_rejects_sobol_plus_parallel() {
        let cfg = sobol_config(1024, 7, SobolConstruction::Chronological).with_parallel(true);
        let err = cfg
            .validate()
            .expect_err("Sobol + parallel must be rejected");
        assert!(err.to_string().contains("Sobol"));
    }

    #[test]
    fn test_validate_rejects_sobol_plus_antithetic() {
        let cfg = sobol_config(1024, 7, SobolConstruction::BrownianBridge).with_antithetic(true);
        let err = cfg
            .validate()
            .expect_err("Sobol + antithetic must be rejected");
        assert!(err.to_string().contains("antithetic"));
    }

    #[test]
    fn sobol_rejects_conflicting_seed_count_and_invalid_blocks() {
        let profile = SobolProfile {
            seed: 0,
            replicates: 2,
            points_per_replicate: 1,
            construction: SobolConstruction::BrownianBridge,
        };
        let mut config = PathDependentPricerConfig::sobol(profile).unwrap();
        config.validate().unwrap();
        assert!(config.clone().with_seed(1).validate().is_err());
        config.num_paths += 1;
        assert!(config.validate().is_err());
        for (replicates, points_per_replicate) in [
            (1, 1),
            (17, 1),
            (2, 0),
            (2, 3),
            (16, 1 << 20),
            (2, usize::MAX),
        ] {
            let invalid = SobolProfile {
                replicates,
                points_per_replicate,
                ..profile
            };
            assert!(PathDependentPricerConfig::sobol(invalid).is_err());
            assert!(serde_json::to_value(invalid).is_err());
        }
    }

    #[test]
    fn test_validate_requires_two_independent_estimators() {
        for antithetic in [false, true] {
            for num_paths in [0, 1] {
                let cfg = PathDependentPricerConfig::new(num_paths)
                    .with_parallel(false)
                    .with_antithetic(antithetic);
                let err = cfg.validate().expect_err("too few independent estimators");
                assert!(err.to_string().contains("num_paths"));
            }
            PathDependentPricerConfig::new(2)
                .with_parallel(false)
                .with_antithetic(antithetic)
                .validate()
                .expect("two estimators, including two antithetic pairs");
        }
    }

    use crate::capture::PathRequest;
    use crate::monte_carlo::payoff::asian::{Asian, AveragingMethod};
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
    use crate::types::OptionType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::math::random::MAX_SOBOL_DIMENSION;
    use finstack_quant_core::math::time_grid::TimeGrid;

    use crate::monte_carlo::payoff::lookback::Lookback;

    #[test]
    fn sobol_grid_checks_density_and_merged_event_dimension() {
        let mut config = sobol_config(8, 0, SobolConstruction::Chronological);
        config.steps_per_year = MAX_SOBOL_DIMENSION as f64;
        let grid = config.build_time_grid(1.0, &[0.5, 1.0]).unwrap();
        assert_eq!(grid.num_steps(), MAX_SOBOL_DIMENSION);
        assert!(config.build_time_grid(1.0, &[0.511]).is_err());
        config.min_steps = MAX_SOBOL_DIMENSION + 1;
        assert!(config.build_time_grid(1.0, &[]).is_err());
    }

    #[test]
    fn sobol_reuses_engine_payoff_and_runtime_validation() {
        let gbm = crate::monte_carlo::process::gbm::GbmParams::new(0.0, 0.0, 0.2)
            .map(GbmProcess::new)
            .unwrap();
        for (paths, maturity_step, discount_factor, message) in [
            (32, 2, 1.0, "event at step 2"),
            (32, 1, -1.0, "discount_factor"),
            (
                crate::monte_carlo::engine::MAX_NUM_PATHS + 1,
                1,
                1.0,
                "maximum",
            ),
        ] {
            let pricer = PathDependentPricer::new(PathDependentPricerConfig {
                num_paths: paths,
                ..sobol_config(32, 7, SobolConstruction::Chronological)
            });
            let payoff = European::new(OptionType::Call, 100.0, 1.0, maturity_step);
            let error = pricer
                .price(
                    &gbm,
                    100.0,
                    finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 1)
                        .expect("valid time grid"),
                    &payoff,
                    Currency::USD,
                    discount_factor,
                )
                .expect_err("specialized Sobol pricing must preserve engine validation");
            assert!(error.to_string().contains(message), "{error}");
        }
    }

    #[test]
    fn sobol_reports_the_failed_replicate_point_and_node() {
        let pricer = PathDependentPricer::new(sobol_config(8, 0, SobolConstruction::Chronological));
        let process = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.0).unwrap());
        let payoff = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![1],
        )
        .unwrap()
        .with_fixing_multipliers(&[f64::MAX])
        .unwrap();
        let error = pricer
            .price(
                &process,
                100.0,
                TimeGrid::uniform(1.0, 3).unwrap(),
                &payoff,
                Currency::USD,
                1.0,
            )
            .unwrap_err();
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(message)
            if message.contains("replicate 0, point 0, node 1")
            && message.contains("Asian arithmetic fixing sum"))
        );
    }

    #[test]
    fn lrm_from_payoff_requires_a_live_asian_fixing() {
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(2).with_parallel(false));
        let gbm = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.2).unwrap());
        let asian = Asian::with_history(
            OptionType::Call,
            90.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![],
            &[100.0],
        )
        .unwrap();
        let grid = TimeGrid::uniform(1.0, 1).unwrap();
        assert!(
            pricer
                .price_with_lrm_greeks_from_payoff(&gbm, 100.0, grid, &asian, Currency::USD, 1.0)
                .is_err()
        );
    }

    #[test]
    fn lrm_rejects_initial_spot_observations_before_simulation() {
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(2).with_parallel(false));
        let gbm = crate::monte_carlo::process::gbm::GbmParams::new(0.0, 0.0, 0.2)
            .map(GbmProcess::new)
            .unwrap();
        let asian = Asian::new(
            crate::types::OptionType::Call,
            90.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![0],
        )
        .unwrap();
        let asian_error = pricer
            .price_with_lrm_greeks_from_payoff(
                &gbm,
                100.0,
                finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 1)
                    .expect("valid time grid"),
                &asian,
                Currency::USD,
                1.0,
            )
            .expect_err("a time-zero fixing has an explicit spot derivative");
        let lookback = Lookback::new(crate::types::OptionType::Call, 90.0, 1.0, 1);
        let lookback_error = pricer
            .price_with_lrm_greeks_from_payoff(
                &gbm,
                100.0,
                finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 1)
                    .expect("valid time grid"),
                &lookback,
                Currency::USD,
                1.0,
            )
            .expect_err("the initial lookback extremum has an explicit spot derivative");
        for error in [asian_error, lookback_error] {
            assert!(error.to_string().contains("common-random-number"));
        }
    }

    #[test]
    fn test_path_dependent_pricer_asian() {
        let config = PathDependentPricerConfig::new(10_000)
            .with_seed(42)
            .with_parallel(false);
        let pricer = PathDependentPricer::new(config);

        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.2).unwrap());

        // Monthly fixings
        let fixing_steps: Vec<usize> = (0..=12).map(|i| i * 21).collect();
        let asian = Asian::new(
            crate::types::OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        let result = pricer
            .price(
                &gbm,
                100.0,
                finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 252)
                    .expect("valid time grid"),
                &asian,
                Currency::USD,
                1.0,
            )
            .expect("should succeed");

        assert!(result.estimate.mean.amount() > 0.0);
        assert!(result.estimate.mean.amount() < 20.0);
    }

    #[test]
    fn test_fully_observed_asian_call_and_put() {
        let pricer = PathDependentPricer::new(
            PathDependentPricerConfig::new(16)
                .with_seed(42)
                .with_parallel(false),
        );
        let gbm = crate::monte_carlo::process::gbm::GbmParams::new(0.05, 0.0, 0.2)
            .map(GbmProcess::new)
            .expect("valid GBM parameters");

        for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
            let call = Asian::with_history(
                crate::types::OptionType::Call,
                100.0,
                2.0,
                averaging,
                Vec::new(),
                &[110.0, 110.0],
            )
            .expect("fully observed call");
            let put = Asian::with_history(
                crate::types::OptionType::Put,
                120.0,
                2.0,
                averaging,
                Vec::new(),
                &[110.0, 110.0],
            )
            .expect("fully observed put");

            let call_value = pricer
                .price(
                    &gbm,
                    150.0,
                    finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 2)
                        .expect("valid time grid"),
                    &call,
                    Currency::USD,
                    0.95,
                )
                .expect("price from historical call fixings");
            let put_value = pricer
                .price(
                    &gbm,
                    150.0,
                    finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 2)
                        .expect("valid time grid"),
                    &put,
                    Currency::USD,
                    0.95,
                )
                .expect("price from historical put fixings");

            // Every path retains the historical average of 110 through reset;
            // simulated spot levels do not enter an already fixed contract.
            assert!((call_value.estimate.mean.amount() - 19.0).abs() < 1e-10);
            assert!((put_value.estimate.mean.amount() - 19.0).abs() < 1e-10);
        }
    }

    #[test]
    fn grid_entry_points_preserve_estimates_and_capture_contracts() {
        let gbm = crate::monte_carlo::process::gbm::GbmParams::new(0.05, 0.0, 0.2)
            .map(GbmProcess::new)
            .expect("valid GBM");
        let call = European::new(OptionType::Call, 100.0, 1.0, 4);
        for config in [
            PathDependentPricerConfig::new(32)
                .with_seed(17)
                .with_parallel(false)
                .with_antithetic(false),
            PathDependentPricerConfig::new(32)
                .with_seed(17)
                .with_parallel(false)
                .with_antithetic(true),
            sobol_config(32, 17, SobolConstruction::BrownianBridge),
        ] {
            let paired = config.antithetic;
            let price = |pricer: PathDependentPricer| {
                pricer
                    .price(
                        &gbm,
                        100.0,
                        TimeGrid::uniform(1.0, 4).expect("grid"),
                        &call,
                        Currency::USD,
                        0.95,
                    )
                    .expect("price")
            };
            let pricer = PathDependentPricer::new(config);
            let plain = price(pricer.clone());
            assert!(plain.capture.is_none());
            let result = price(pricer.with_capture(PathRequest::sample(7, 123)));
            assert_eq!(plain.estimate, result.estimate);
            assert_eq!(plain.run, result.run);
            assert_eq!(result.run.expect("metadata").seed, Some(17));
            let dataset = result.capture.unwrap().paths.unwrap();
            assert_eq!(dataset.paths.len(), 7);
            assert_eq!(dataset.num_paths_total, if paired { 64 } else { 32 });
            for path in dataset.paths {
                assert_eq!(path.partner, paired.then_some(path.path_id ^ 1));
            }
        }
    }

    #[test]
    fn cashflow_only_asian_observations_match_in_serial_and_parallel() {
        let mut settings = daily_asian(600);
        settings.averaging = AveragingMethod::Geometric;
        let mut market = call_market();
        market.rate = 0.03;
        let mut request = PathRequest::all();
        request.events = false;
        request.states = false;
        let price = |parallel| {
            PathDependentPricer::new(
                PathDependentPricerConfig::new(6000)
                    .with_antithetic(false)
                    .with_parallel(parallel)
                    .with_seed(13),
            )
            .with_capture(request)
            .price_asian(&market, &settings, None)
            .unwrap()
        };
        let serial = price(false);
        let parallel = price(true);
        assert_eq!(serial.estimate, parallel.estimate);
        let rows = |result: crate::monte_carlo::results::MonteCarloResult| {
            let capture = result.capture.unwrap();
            assert_eq!(capture.error, None);
            let paths = capture.paths.unwrap();
            assert_eq!(paths.paths.len(), 6000);
            assert!(paths.paths.iter().all(|p| {
                p.events.is_empty()
                    && p.times.is_empty()
                    && p.states.is_empty()
                    && p.cashflows.len() == 1
                    && p.cashflows[0].discount_factor.is_some()
            }));
            serde_json::to_value(&paths.paths).unwrap()
        };
        assert_eq!(rows(serial), rows(parallel));
    }

    #[test]
    fn streamed_asian_admission_includes_the_grid_and_incoming_legs() {
        use crate::monte_carlo::convenience::pricing_grid;
        use crate::monte_carlo::engine::McEngine;
        let steps = 32_768;
        let paths = 2048;
        let request = PathRequest::all();
        assert!(request.storage_bytes(paths, steps, 1, false).is_err());
        crate::capture::with_path_chunks(
            |_| unreachable!("admission does not simulate"),
            || {
                let grid = TimeGridSpec::Uniform {
                    expiry: 1.,
                    num_steps: steps,
                };
                let live = |paired| {
                    let bytes = request
                        .storage_bytes_for_run(paths, steps, 1, false, paired)
                        .unwrap();
                    let groups = if paired { paths / 2 } else { paths };
                    let extra = McEngine::pricing_storage_bytes(groups, 100, false, bytes).unwrap()
                        + 2 * size_of::<AsianFixing>();
                    assert!(pricing_grid(&grid, 1., groups, paired, 1, extra).is_ok());
                    bytes
                };
                let row = request.storage_bytes(1, steps, 1, false).unwrap();
                let single = live(false);
                let pair = live(true);
                assert!(single < 70_000_000);
                assert!(pair >= single + row - size_of::<crate::capture::CapturedPath>());
            },
        );
    }

    #[test]
    fn sobol_capture_groups_are_replicates_across_all_delivery_modes() {
        use std::{cell::Cell, rc::Rc};
        let profile = SobolProfile {
            seed: 9,
            replicates: 3,
            points_per_replicate: 4,
            construction: SobolConstruction::Chronological,
        };
        let settings = daily_asian(3);
        let price = |request| {
            PathDependentPricer::new(PathDependentPricerConfig::sobol(profile).unwrap())
                .with_capture(request)
                .price_asian(&call_market(), &settings, None)
                .unwrap()
        };
        let result = price(PathRequest::all());
        assert_eq!(result.estimate.num_paths, 3);
        let all = result.capture.unwrap().paths.unwrap();
        assert_eq!(
            all.paths.iter().map(|p| p.group).collect::<Vec<_>>(),
            [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2]
        );
        let sample = price(PathRequest::sample(7, 99));
        for path in &sample.capture.unwrap().paths.unwrap().paths {
            assert_eq!(path.group, all.path(path.path_id).unwrap().group);
        }
        let count = Rc::new(Cell::new(0));
        let received = Rc::clone(&count);
        let streamed = crate::capture::with_path_chunks(
            move |chunk| {
                for path in &chunk.paths {
                    assert_eq!(path.path_id, received.get());
                    assert_eq!(path.group, path.path_id / 4);
                    assert_eq!(path.replicate, Some(path.group));
                    assert_eq!(path.point_index, Some(path.path_id % 4));
                    received.set(path.path_id + 1);
                }
                Ok(())
            },
            || price(PathRequest::all()),
        );
        assert_eq!(count.get(), 12);
        assert_eq!(streamed.estimate, result.estimate);
        assert_eq!(streamed.capture.unwrap().streamed_paths, 12);
    }

    #[test]
    fn test_sampled_path_capture_prices_and_records_subset() {
        let mut config = PathDependentPricerConfig::new(256)
            .with_seed(42)
            .with_parallel(false)
            .with_antithetic(false);
        config.capture = Some(PathRequest::sample(32, 17));
        let pricer = PathDependentPricer::new(config);
        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.2).expect("valid GBM parameters"));
        let call = European::new(OptionType::Call, 100.0, 1.0, 4);

        let result = pricer
            .price(
                &gbm,
                100.0,
                TimeGrid::uniform(1.0, 4).expect("grid"),
                &call,
                Currency::USD,
                0.95,
            )
            .expect("sampled path capture should succeed");

        assert!(result.estimate.mean.amount().is_finite());
        assert!(result.estimate.mean.amount() > 0.0);
        let captured = result
            .capture
            .as_ref()
            .unwrap()
            .paths
            .as_ref()
            .expect("sampled paths should exist");
        assert_eq!(captured.num_paths_total, 256);
        assert_eq!(captured.request, PathRequest::sample(32, 17));
        assert!(!captured.is_complete());
        assert_eq!(captured.paths.len(), 32);
        assert!(
            captured
                .paths
                .iter()
                .all(|path| path.times.len() == 5 && path.states.len() == 5)
        );
    }

    /// LRM Greeks must use the joint path-density score, not the terminal
    /// marginal score (quant . Discriminating case: a
    /// single-fixing "Asian" at step n/2 is exactly a European call on
    /// `S_{T/2}` paid at T, with closed forms
    /// `delta = e^{-rT} e^{(r-q)τ} N(d₁)` and
    /// `vega = e^{-rT} e^{(r-q)τ} S₀ φ(d₁) √τ` (per unit vol), τ = T/2.
    /// The previous terminal-shock implementation converged to ≈ half the
    /// true delta for this payoff.
    #[test]
    fn test_lrm_greeks_unbiased_for_path_dependent_payoff() {
        use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};

        let (s0, k, r, q, sigma, t) = (100.0, 100.0, 0.05, 0.01, 0.2, 1.0);
        let num_steps = 10usize;
        let fixing_step = num_steps / 2;
        let tau = t * fixing_step as f64 / num_steps as f64;

        let config = PathDependentPricerConfig::new(100_000)
            .with_seed(42)
            .with_parallel(false);
        let pricer = PathDependentPricer::new(config);
        let gbm = GbmProcess::new(GbmParams::new(r, q, sigma).unwrap());
        let payoff = Asian::new(
            crate::types::OptionType::Call,
            k,
            1.0,
            AveragingMethod::Arithmetic,
            vec![fixing_step],
        )
        .expect("nonempty fixing schedule");

        let df = (-r * t).exp();
        let greeks = pricer
            .price_with_lrm_greeks_from_payoff(
                &gbm,
                s0,
                finstack_quant_core::math::time_grid::TimeGrid::uniform(t, num_steps)
                    .expect("valid time grid"),
                &payoff,
                Currency::USD,
                df,
            )
            .expect("LRM pricing should succeed");
        let (delta, vega) = (greeks.delta.mean, greeks.vega.mean);
        assert_eq!(greeks.delta.num_paths, 100_000);
        assert_eq!(greeks.price.num_paths, 100_000);
        assert!(greeks.delta.stderr > 0.0 && greeks.vega.stderr > 0.0);

        let d1 = ((s0 / k).ln() + (r - q + 0.5 * sigma * sigma) * tau) / (sigma * tau.sqrt());
        let growth = ((r - q) * tau).exp();
        let delta_true = df * growth * norm_cdf(d1).expect("valid Gaussian variate");
        let vega_true =
            df * growth * s0 * norm_pdf(d1).expect("valid Gaussian variate") * tau.sqrt() * 0.01;

        // ≈5σ/8σ statistical tolerances at 100k paths; the old terminal-score
        // estimator was off by ≈50% (≈0.3 absolute in delta), far outside.
        assert!(
            (delta - delta_true).abs() < 0.025,
            "LRM delta {delta} should match closed form {delta_true}"
        );
        assert!(
            (vega - vega_true).abs() < 0.05,
            "LRM vega {vega} should match closed form {vega_true}"
        );
    }

    #[test]
    fn lrm_greeks_reject_degenerate_inputs_and_impossible_allocations() {
        let pricer = PathDependentPricer::new(
            PathDependentPricerConfig::new(1_000)
                .with_seed(42)
                .with_parallel(false),
        );
        let price = |spot: f64, vol: f64, expiry: f64, num_steps: usize| {
            pricer.price_with_lrm_greeks(
                &crate::types::OptionMarketParams {
                    option_type: crate::types::OptionType::Call,
                    spot,
                    strike: 100.0,
                    rate: 0.03,
                    dividend_yield: 0.01,
                    volatility: vol,
                    time_to_expiry: expiry,
                },
                &AsianMcSettings {
                    time_grid: TimeGridSpec::Uniform { expiry, num_steps },
                    ..daily_asian(1)
                },
                Some(Currency::USD),
            )
        };
        price(100.0, 0.2, 1.0, 12).expect("valid inputs price");
        for (label, result) in [
            ("zero spot", price(0.0, 0.2, 1.0, 12)),
            ("negative spot", price(-100.0, 0.2, 1.0, 12)),
            ("non-finite spot", price(f64::NAN, 0.2, 1.0, 12)),
            ("zero vol", price(100.0, 0.0, 1.0, 12)),
            ("zero expiry", price(100.0, 0.2, 0.0, 12)),
            ("zero steps", price(100.0, 0.2, 1.0, 0)),
        ] {
            assert!(result.is_err(), "{label} must be rejected");
        }

        assert!(price(100.0, 0.2, 1.0, usize::MAX).is_err());
    }

    /// Likelihood-ratio Asian Greeks against central common-random-number
    /// bumps of the plain Asian pricer on the same seed. The bump estimates
    /// reuse every shock, so their own sampling error is far below the
    /// likelihood-ratio standard error that sets the tolerance.
    #[test]
    fn lrm_asian_greeks_match_common_random_number_bumps() {
        let (spot, strike, rate, div_yield, vol, expiry) = (100.0, 100.0, 0.04, 0.01, 0.25, 1.0);
        let num_steps = 12;
        let pricer = PathDependentPricer::new(
            PathDependentPricerConfig::new(100_000)
                .with_seed(7)
                .with_parallel(false),
        );
        for option_type in [
            crate::types::OptionType::Call,
            crate::types::OptionType::Put,
        ] {
            let plain = |spot: f64, vol: f64| -> f64 {
                pricer
                    .price_asian(
                        &crate::types::OptionMarketParams {
                            option_type,
                            spot,
                            strike,
                            rate,
                            dividend_yield: div_yield,
                            volatility: vol,
                            time_to_expiry: expiry,
                        },
                        &daily_asian(num_steps),
                        Some(Currency::USD),
                    )
                    .expect("plain Asian price")
                    .estimate
                    .mean
                    .amount()
            };
            let greeks = pricer
                .price_with_lrm_greeks(
                    &crate::types::OptionMarketParams {
                        option_type,
                        spot,
                        strike,
                        rate,
                        dividend_yield: div_yield,
                        volatility: vol,
                        time_to_expiry: expiry,
                    },
                    &daily_asian(num_steps),
                    Some(Currency::USD),
                )
                .expect("LRM Asian price");

            // Scoring the same paths must not change the price estimate.
            assert_eq!(
                greeks.price.mean.amount().to_bits(),
                plain(spot, vol).to_bits(),
                "{option_type:?} price"
            );

            let spot_bump = 0.5;
            let bump_delta =
                (plain(spot + spot_bump, vol) - plain(spot - spot_bump, vol)) / (2.0 * spot_bump);
            // Per volatility point: a 0.01 bump each way, divided by two points.
            let bump_vega = (plain(spot, vol + 0.01) - plain(spot, vol - 0.01)) / 2.0;

            assert!(greeks.delta.stderr > 0.0 && greeks.vega.stderr > 0.0);
            assert!(
                (greeks.delta.mean - bump_delta).abs() < 5.0 * greeks.delta.stderr,
                "{option_type:?} delta: LRM {} +/- {}, bump {bump_delta}",
                greeks.delta.mean,
                greeks.delta.stderr
            );
            assert!(
                (greeks.vega.mean - bump_vega).abs() < 5.0 * greeks.vega.stderr,
                "{option_type:?} vega: LRM {} +/- {}, bump {bump_vega}",
                greeks.vega.mean,
                greeks.vega.stderr
            );
        }
    }

    /// Independently reconstruct all three replicate means, including seed zero.
    #[test]
    fn sobol_replicate_means_define_price_and_descriptive_spread() {
        use crate::monte_carlo::results::Sampling;
        use finstack_quant_core::math::random::SobolRng;
        let profile = SobolProfile {
            seed: 0x534F_424F_4C53_4352,
            replicates: 3,
            points_per_replicate: 4,
            construction: SobolConstruction::Chronological,
        };
        let config = PathDependentPricerConfig::sobol(profile).unwrap();
        let gbm = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.2).unwrap());
        let payoff = European::new(OptionType::Call, 100.0, 1.0, 1);
        let result = PathDependentPricer::new(config)
            .price(
                &gbm,
                100.0,
                TimeGrid::uniform(1.0, 1).unwrap(),
                &payoff,
                Currency::USD,
                1.0,
            )
            .unwrap();
        let means = (0..3_u64)
            .map(|r| {
                let mut rng =
                    SobolRng::new(1, Some(r.wrapping_mul(0x9E37_79B9_7F4A_7C15))).unwrap();
                (0..4)
                    .map(|_| {
                        let mut point = [0.0];
                        rng.fill_std_normals(&mut point).unwrap();
                        (100.0 * (-0.02 + 0.2 * point[0]).exp() - 100.0).max(0.0)
                    })
                    .sum::<f64>()
                    / 4.0
            })
            .collect::<Vec<_>>();
        let expected = means.iter().sum::<f64>() / 3.0;
        let sd = (means.iter().map(|m| (m - expected).powi(2)).sum::<f64>() / 2.0).sqrt();
        assert!((result.estimate.mean.amount() - expected).abs() < 1e-12);
        assert_eq!(
            (
                result.estimate.num_paths,
                result.estimate.num_simulated_paths
            ),
            (3, 12)
        );
        assert!(
            result.estimate.stderr.is_none()
                && result.estimate.ci_95.is_none()
                && result.estimate.relative_stderr().is_none()
        );
        let Sampling::Sobol {
            replicate_std_dev, ..
        } = result.estimate.sampling
        else {
            panic!("missing Sobol diagnostics")
        };
        assert!((replicate_std_dev - sd).abs() < 1e-12);
        assert!(
            PathDependentPricerConfig::sobol(SobolProfile {
                points_per_replicate: 5,
                ..profile
            })
            .is_err()
        );
    }

    #[test]
    fn test_path_dependent_pricer_lookback() {
        let config = PathDependentPricerConfig::new(10_000)
            .with_seed(42)
            .with_parallel(false);
        let pricer = PathDependentPricer::new(config);

        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.0, 0.3).unwrap());
        let lookback = Lookback::new(crate::types::OptionType::Call, 100.0, 1.0, 252);

        let result = pricer
            .price(
                &gbm,
                100.0,
                finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 252)
                    .expect("valid time grid"),
                &lookback,
                Currency::USD,
                1.0,
            )
            .expect("should succeed");

        assert!(result.estimate.mean.amount() > 0.0);
    }

    #[test]
    fn test_sobol_price_custom_grid_multiple_paths() {
        let config = sobol_config(8, 7, SobolConstruction::Chronological);
        let pricer = PathDependentPricer::new(config);
        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.0, 0.2).unwrap());
        let time_grid = TimeGrid::uniform(1.0, 4).expect("grid should build");
        let fixing_steps = vec![1, 2, 3, 4];
        let asian = Asian::new(
            crate::types::OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        let result = pricer
            .price(&gbm, 100.0, time_grid, &asian, Currency::USD, 1.0)
            .expect("Sobol pricing should succeed for multiple paths");

        assert_eq!(
            (
                result.estimate.num_paths,
                result.estimate.num_simulated_paths
            ),
            (2, 8)
        );
    }

    #[test]
    fn sobol_capture_retains_original_replicate_membership_and_quantiles() {
        fn interpolated_percentile(sorted_values: &[f64], percentile: f64) -> f64 {
            let rank = percentile * (sorted_values.len() - 1) as f64;
            let lower = rank.floor() as usize;
            let upper = rank.ceil() as usize;
            if lower == upper {
                sorted_values[lower]
            } else {
                let weight = rank - lower as f64;
                sorted_values[lower] * (1.0 - weight) + sorted_values[upper] * weight
            }
        }

        let mut config = sobol_config(8, 11, SobolConstruction::BrownianBridge);
        config.capture = Some(PathRequest::all());
        let pricer = PathDependentPricer::new(config);
        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.0, 0.2).unwrap());
        let fixing_steps = vec![1, 2, 3, 4];
        let asian = Asian::new(
            crate::types::OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        let first = pricer
            .price(
                &gbm,
                100.0,
                TimeGrid::uniform(1.0, 4).expect("grid"),
                &asian,
                Currency::USD,
                1.0,
            )
            .expect("Sobol path capture should succeed for multiple paths");
        let second = pricer
            .price(
                &gbm,
                100.0,
                TimeGrid::uniform(1.0, 4).expect("grid"),
                &asian,
                Currency::USD,
                1.0,
            )
            .expect("repeated Sobol path capture should succeed");

        assert_eq!(
            (first.estimate.num_paths, first.estimate.num_simulated_paths),
            (2, 8)
        );
        assert_eq!(
            first
                .capture
                .as_ref()
                .unwrap()
                .paths
                .as_ref()
                .map(|p| p.paths.len())
                .unwrap_or(0),
            8
        );

        let wire = serde_json::to_value(&first).expect("serializable Sobol run");
        let restored: crate::monte_carlo::results::MonteCarloResult =
            serde_json::from_value(wire).expect("matching Sobol replay metadata");
        assert_eq!(restored.estimate.num_simulated_paths, 8);
        let captured = first
            .capture
            .as_ref()
            .unwrap()
            .paths
            .as_ref()
            .expect("paths should be captured");
        let repeated = second
            .capture
            .as_ref()
            .unwrap()
            .paths
            .as_ref()
            .expect("repeated paths should be captured");
        assert_eq!(captured.paths.len(), repeated.paths.len());
        for (path_a, path_b) in captured.paths.iter().zip(&repeated.paths) {
            assert_eq!(path_a.path_id, path_b.path_id);
            assert_eq!(path_a.pv.to_bits(), path_b.pv.to_bits());
            assert_eq!(path_a.replicate, Some(path_a.path_id / 4));
            assert_eq!(path_a.point_index, Some(path_a.path_id % 4));
            assert_eq!(path_a.states, path_b.states);
            assert_eq!(path_a.times, path_b.times);
            assert_eq!(path_a.payoffs, path_b.payoffs);
        }

        let mut final_values: Vec<f64> = captured.paths.iter().map(|path| path.pv).collect();
        final_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let len = final_values.len();
        let expected_median = if len.is_multiple_of(2) {
            (final_values[len / 2 - 1] + final_values[len / 2]) / 2.0
        } else {
            final_values[len / 2]
        };
        let expected_p25 = interpolated_percentile(&final_values, 0.25);
        let expected_p75 = interpolated_percentile(&final_values, 0.75);

        let summary = captured.distribution.as_ref().expect("retained statistics");
        assert_eq!(summary.median, expected_median);
        assert_eq!(summary.percentile_25, expected_p25);
        assert_eq!(summary.percentile_75, expected_p75);
        assert_eq!(summary.min, final_values[0]);
        assert_eq!(summary.max, final_values[len - 1]);
    }

    #[test]
    fn test_sobol_brownian_bridge_supports_irregular_grid() {
        let config = sobol_config(8, 13, SobolConstruction::BrownianBridge);
        let pricer = PathDependentPricer::new(config);
        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.0, 0.2).unwrap());
        let time_grid = TimeGrid::from_times(vec![0.0, 0.2, 0.55, 1.0]).expect("grid should build");
        let fixing_steps = vec![1, 2, 3];
        let asian = Asian::new(
            crate::types::OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        let result = pricer
            .price(&gbm, 100.0, time_grid, &asian, Currency::USD, 1.0)
            .expect("Irregular-grid Sobol Brownian bridge pricing should succeed");

        assert_eq!(
            (
                result.estimate.num_paths,
                result.estimate.num_simulated_paths
            ),
            (2, 8)
        );
    }

    #[test]
    fn test_sobol_rejects_excessive_dimension() {
        let config = sobol_config(2, 17, SobolConstruction::Chronological);
        let pricer = PathDependentPricer::new(config);
        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.0, 0.2).unwrap());
        let fixing_steps = vec![MAX_SOBOL_DIMENSION + 1];
        let asian = Asian::new(
            crate::types::OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        let err = pricer
            .price(
                &gbm,
                100.0,
                finstack_quant_core::math::time_grid::TimeGrid::uniform(
                    1.0,
                    MAX_SOBOL_DIMENSION + 1,
                )
                .expect("valid time grid"),
                &asian,
                Currency::USD,
                1.0,
            )
            .expect_err("excessive Sobol dimension should be rejected");

        assert!(err.to_string().contains("Sobol"));
    }

    #[test]
    fn price_gbm_asian_call_atm_is_positive() {
        let pricer = PathDependentPricer::new(
            PathDependentPricerConfig::new(2_000)
                .with_seed(42)
                .with_parallel(false),
        );
        let result = pricer
            .price_asian(
                &crate::types::OptionMarketParams {
                    option_type: crate::types::OptionType::Call,
                    spot: 100.0,
                    strike: 100.0,
                    rate: 0.05,
                    dividend_yield: 0.0,
                    volatility: 0.2,
                    time_to_expiry: 1.0,
                },
                &daily_asian(12),
                Some(Currency::USD),
            )
            .expect("Asian call pricing should succeed");
        assert!(result.estimate.mean.amount() > 0.0);
    }

    #[test]
    fn price_gbm_asian_put_atm_is_positive() {
        let pricer = PathDependentPricer::new(
            PathDependentPricerConfig::new(2_000)
                .with_seed(42)
                .with_parallel(false),
        );
        let result = pricer
            .price_asian(
                &crate::types::OptionMarketParams {
                    option_type: crate::types::OptionType::Put,
                    spot: 100.0,
                    strike: 100.0,
                    rate: 0.05,
                    dividend_yield: 0.0,
                    volatility: 0.2,
                    time_to_expiry: 1.0,
                },
                &daily_asian(12),
                Some(Currency::USD),
            )
            .expect("Asian put pricing should succeed");
        assert!(result.estimate.mean.amount() > 0.0);
    }

    /// The references use an independent Philox-4x32-10 and reflected Box–Muller
    /// implementation, direct GBM averaging, and two-pass sample standard errors.
    /// They cover call/put, ordinary/antithetic sampling, and both joint-density scores.
    #[test]
    fn seeded_gbm_asian_prices_and_scores_match_independent_reference() {
        const EXPECTED: [f64; 36] = [
            6.917895688676028,
            0.4987205883794049,
            6.351896473050624,
            0.3701560025674384,
            12.442001387555337,
            0.6525223654989073,
            2.730854558423357,
            0.23512676151583928,
            2.425365368573234,
            0.29871951989664663,
            15.77033155046684,
            0.5328260622224886,
            7.695843219801653,
            0.2743338158588275,
            5.756545624462204,
            0.17678004245987322,
            13.926293553001408,
            0.2550450012457795,
            2.3766187264277625,
            0.1423359093765034,
            2.3505780520822483,
            0.17955158417434333,
            14.852697294079867,
            0.09422589104155085,
            7.2652723643646695,
            0.6738587120298595,
            0.5737309142702524,
            0.11179889485760279,
            0.2844740978108626,
            0.13266242988559637,
            5.614876535584638,
            0.5226074174710704,
            -0.47141690055608493,
            0.092812477014451,
            0.501221875748187,
            0.14008795855369172,
        ];
        let mut actual = Vec::new();
        for antithetic in [false, true] {
            let pricer = PathDependentPricer::new(
                PathDependentPricerConfig::new(512)
                    .with_seed(7)
                    .with_parallel(false)
                    .with_antithetic(antithetic),
            );
            for (strike, num_steps) in [(100.0, 12), (90.0, 5), (115.0, 30)] {
                let call = pricer
                    .price_asian(
                        &crate::types::OptionMarketParams {
                            option_type: crate::types::OptionType::Call,
                            spot: 100.0,
                            strike,
                            rate: 0.05,
                            dividend_yield: 0.02,
                            volatility: 0.25,
                            time_to_expiry: 1.0,
                        },
                        &daily_asian(num_steps),
                        Some(Currency::USD),
                    )
                    .expect("call");
                let put = pricer
                    .price_asian(
                        &crate::types::OptionMarketParams {
                            option_type: crate::types::OptionType::Put,
                            spot: 100.0,
                            strike,
                            rate: 0.05,
                            dividend_yield: 0.02,
                            volatility: 0.25,
                            time_to_expiry: 1.0,
                        },
                        &daily_asian(num_steps),
                        Some(Currency::USD),
                    )
                    .expect("put");
                for result in [call, put] {
                    actual.push(result.estimate.mean.amount());
                    actual.push(result.estimate.stderr.expect("Philox standard error"));
                }
            }
        }
        let lrm_pricer = PathDependentPricer::new(
            PathDependentPricerConfig::new(256)
                .with_seed(11)
                .with_parallel(false)
                .with_antithetic(false),
        );
        for option_type in [
            crate::types::OptionType::Call,
            crate::types::OptionType::Put,
        ] {
            let greeks = lrm_pricer
                .price_with_lrm_greeks(
                    &crate::types::OptionMarketParams {
                        option_type,
                        spot: 100.0,
                        strike: 100.0,
                        rate: 0.05,
                        dividend_yield: 0.02,
                        volatility: 0.25,
                        time_to_expiry: 1.0,
                    },
                    &daily_asian(8),
                    Some(Currency::USD),
                )
                .expect("lrm greeks");
            actual.push(greeks.price.mean.amount());
            actual.push(greeks.price.stderr.expect("Philox standard error"));
            actual.push(greeks.delta.mean);
            actual.push(greeks.delta.stderr);
            actual.push(greeks.vega.mean);
            actual.push(greeks.vega.stderr);
        }
        assert_eq!(actual.len(), EXPECTED.len());
        for (i, (actual, expected)) in actual.into_iter().zip(EXPECTED).enumerate() {
            // libm evaluation, statistics summation and decimal currency
            // conversion can vary by a few ULP across supported targets.
            assert!(
                (actual - expected).abs() <= 5e-13 * expected.abs().max(1.0),
                "Asian estimator {i}: got {actual}, reference {expected}"
            );
        }
    }
}

mod asian_pair_tests {
    use super::{PathDependentPricer, PathDependentPricerConfig};
    use crate::capture::PathRequest;
    use crate::monte_carlo::control_variate::apply_control_variate;
    use crate::monte_carlo::engine::MAX_NUM_PATHS;
    use crate::monte_carlo::payoff::asian::{Asian, AveragingMethod};
    use crate::monte_carlo::process::gbm::{DriftSchedule, GbmParams, GbmProcess};
    use crate::types::OptionType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::math::stats::OnlineCovariance;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use std::sync::Arc;

    const DISCOUNT_FACTOR: f64 = 0.94;

    fn process() -> GbmProcess {
        let drift = DriftSchedule::new(vec![0.0, 0.2, 0.6, 1.0], vec![0.0, 0.006, 0.024, 0.037])
            .expect("nonflat carry schedule");
        GbmProcess::new(GbmParams::new(0.04, 0.01, 0.3).expect("GBM parameters"))
            .with_drift_schedule(Arc::new(drift))
    }

    fn grid() -> TimeGrid {
        TimeGrid::from_times(vec![0.0, 0.07, 0.18, 0.43, 0.69, 1.0])
            .expect("irregular observation grid")
    }

    fn payoff(option_type: OptionType, quantity: f64, averaging: AveragingMethod) -> Asian {
        Asian::with_history(
            option_type,
            100.0,
            quantity,
            averaging,
            vec![0, 1, 3, 3, 5],
            &[90.0, 103.0],
        )
        .expect("seasoned Asian contract")
        .with_fixing_multipliers(&[0.95, 1.03, 1.0, 1.08, 0.97])
        .expect("distinct multipliers at repeated fixing steps")
    }

    fn config(num_paths: usize) -> PathDependentPricerConfig {
        PathDependentPricerConfig {
            chunk_size: 17,
            ..PathDependentPricerConfig::new(num_paths)
                .with_seed(0x1234_5678)
                .with_parallel(false)
                .with_antithetic(false)
        }
    }

    fn values(moments: &OnlineCovariance) -> [f64; 5] {
        [
            moments
                .get_mean_x()
                .expect("finite mean_x")
                .expect("non-empty mean_x"),
            moments
                .get_mean_y()
                .expect("finite mean_y")
                .expect("non-empty mean_y"),
            moments
                .get_variance_x()
                .expect("finite variance_x")
                .expect("at least 2 samples for variance_x"),
            moments
                .get_variance_y()
                .expect("finite variance_y")
                .expect("at least 2 samples for variance_y"),
            moments
                .get_covariance()
                .expect("finite covariance")
                .expect("at least 2 samples for covariance"),
        ]
    }

    // Retain the old two-pass, global point-order fold as an independent
    // reference. No candidate pair implementation is used here.
    fn captured_reference(
        config: &PathDependentPricerConfig,
        option_type: OptionType,
        quantity: f64,
    ) -> OnlineCovariance {
        let mut capture_config = config.clone();
        capture_config.capture = Some(PathRequest::all());
        let pricer = PathDependentPricer::new(capture_config);
        let gbm = process();
        let capture = |averaging| {
            pricer
                .price(
                    &gbm,
                    100.0,
                    grid(),
                    &payoff(option_type, quantity, averaging),
                    Currency::USD,
                    DISCOUNT_FACTOR,
                )
                .expect("independent scalar capture")
        };
        let arithmetic = capture(AveragingMethod::Arithmetic);
        let geometric = capture(AveragingMethod::Geometric);
        for result in [&arithmetic, &geometric] {
            assert_eq!(result.estimate.num_paths, config.num_paths);
            assert_eq!(result.estimate.num_simulated_paths, config.num_paths);
            let paths = result
                .capture
                .as_ref()
                .unwrap()
                .paths
                .as_ref()
                .expect("complete path capture");
            assert_eq!(paths.num_paths_total, config.num_paths);
            assert_eq!(paths.paths.len(), config.num_paths);
        }
        let mut reference = OnlineCovariance::new();
        for (path_id, (arithmetic, geometric)) in arithmetic
            .capture
            .as_ref()
            .unwrap()
            .paths
            .as_ref()
            .expect("arithmetic capture")
            .paths
            .iter()
            .zip(
                &geometric
                    .capture
                    .as_ref()
                    .unwrap()
                    .paths
                    .as_ref()
                    .expect("geometric capture")
                    .paths,
            )
            .enumerate()
        {
            assert_eq!(arithmetic.path_id, path_id);
            assert_eq!(geometric.path_id, path_id);
            assert!(arithmetic.pv.is_finite() && geometric.pv.is_finite());
            reference
                .update(arithmetic.pv, geometric.pv)
                .expect("finite paired payoffs");
        }
        reference
    }

    fn assert_moments_close(
        actual: &OnlineCovariance,
        reference: &OnlineCovariance,
        quantity: f64,
    ) {
        assert_eq!(actual.get_count(), reference.get_count());
        for (index, (actual, reference)) in values(actual)
            .into_iter()
            .zip(values(reference))
            .enumerate()
        {
            let scale = if index < 2 {
                quantity
            } else {
                quantity * quantity
            };
            assert!(actual.is_finite() && reference.is_finite());
            assert!(
                ((actual - reference) / scale).abs() <= 1e-10,
                "moment {index}: actual={actual:.17e}, reference={reference:.17e}, scale={scale}"
            );
        }
    }

    #[test]
    fn asian_pair_philox_matches_captured_moments_and_parallel_bits() {
        let config = config(65);
        let gbm = process();
        for option_type in [OptionType::Call, OptionType::Put] {
            for quantity in [1.0, 250.0] {
                let reference = captured_reference(&config, option_type, quantity);
                let arithmetic = payoff(option_type, quantity, AveragingMethod::Arithmetic);
                let price = |parallel| {
                    PathDependentPricer::new(config.clone().with_parallel(parallel))
                        .price_asian_pair(
                            &gbm,
                            100.0,
                            grid(),
                            &arithmetic,
                            Currency::USD,
                            DISCOUNT_FACTOR,
                        )
                        .expect("paired Philox moments")
                        .0
                };
                let serial = price(false);
                let parallel = price(true);
                assert_eq!(serial.get_count(), config.num_paths);
                assert_moments_close(&serial, &reference, quantity);
                assert_moments_close(&parallel, &reference, quantity);
                assert_eq!(
                    values(&serial).map(f64::to_bits),
                    values(&parallel).map(f64::to_bits)
                );
            }
        }
    }

    #[test]
    fn asian_pair_rejects_pooled_sobol_moments() {
        for construction in [
            super::SobolConstruction::Chronological,
            super::SobolConstruction::BrownianBridge,
        ] {
            let error = PathDependentPricer::new(super::sobol_config(32, 7, construction))
                .price_asian_pair(
                    &process(),
                    100.0,
                    grid(),
                    &payoff(OptionType::Call, 1.0, AveragingMethod::Arithmetic),
                    Currency::USD,
                    DISCOUNT_FACTOR,
                )
                .expect_err("pooled points are not independent observations");
            assert!(error.to_string().contains("Sobol"));
        }
    }

    #[test]
    fn asian_pair_zero_volatility_and_fully_observed_contracts_preserve_constant_payoffs() {
        let zero_volatility =
            GbmProcess::new(GbmParams::new(0.0, 0.0, 0.0).expect("zero-volatility GBM"));
        let future = Asian::new(
            OptionType::Call,
            90.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![0, 2, 2, 5],
        )
        .expect("future deterministic fixings");
        let observed = Asian::with_history(
            OptionType::Call,
            90.0,
            1.0,
            AveragingMethod::Arithmetic,
            Vec::new(),
            &[100.0, 100.0],
        )
        .expect("fully observed contract");
        for (gbm, arithmetic) in [(zero_volatility, future), (process(), observed)] {
            for chunk_size in [7, 35] {
                let config = PathDependentPricerConfig {
                    chunk_size,
                    ..config(35)
                };
                let actual = PathDependentPricer::new(config)
                    .price_asian_pair(
                        &gbm,
                        100.0,
                        grid(),
                        &arithmetic,
                        Currency::USD,
                        DISCOUNT_FACTOR,
                    )
                    .expect("deterministic paired payoffs")
                    .0;
                assert_eq!(actual.get_count(), 35);
                let mean_x = actual
                    .get_mean_x()
                    .expect("finite mean_x")
                    .expect("non-empty");
                let mean_y = actual
                    .get_mean_y()
                    .expect("finite mean_y")
                    .expect("non-empty");
                let var_x = actual
                    .get_variance_x()
                    .expect("finite var_x")
                    .expect("35 samples");
                let var_y = actual
                    .get_variance_y()
                    .expect("finite var_y")
                    .expect("35 samples");
                let cov = actual
                    .get_covariance()
                    .expect("finite cov")
                    .expect("35 samples");
                assert!((mean_x - 10.0 * DISCOUNT_FACTOR).abs() < 1e-12);
                assert!((mean_y - 10.0 * DISCOUNT_FACTOR).abs() < 1e-12);
                // A single Philox chunk gives exact
                // zero. Weighted multi-chunk means can round.
                if chunk_size == 35 {
                    assert_eq!(var_x, 0.0);
                    assert_eq!(var_y, 0.0);
                    assert_eq!(cov, 0.0);
                } else {
                    assert!(var_x.abs() < 1e-10);
                    assert!(var_y.abs() < 1e-10);
                    assert!(cov.abs() < 1e-10);
                }
            }
        }
    }

    #[test]
    fn asian_pair_preserves_control_adjustment_at_small_notionals() {
        let config = config(65);
        let gbm = process();
        let unit_reference = captured_reference(&config, OptionType::Call, 1.0);
        let unit_var_y = unit_reference
            .get_variance_y()
            .expect("finite var_y")
            .expect("65 samples");
        assert!(unit_var_y.is_finite() && unit_var_y > 0.0);
        for target_variance in [0.5e-10, 2.0e-10] {
            let quantity = (target_variance / unit_var_y).sqrt();
            let reference = captured_reference(&config, OptionType::Call, quantity);
            let actual = PathDependentPricer::new(config.clone())
                .price_asian_pair(
                    &gbm,
                    100.0,
                    grid(),
                    &payoff(OptionType::Call, quantity, AveragingMethod::Arithmetic),
                    Currency::USD,
                    DISCOUNT_FACTOR,
                )
                .expect("paired moments for small notionals")
                .0;
            assert_moments_close(&actual, &reference, quantity);
            // Offset the anchor so that the adjustment is visible even at
            // very small notionals.
            let ref_mean_y = reference
                .get_mean_y()
                .expect("finite mean_y")
                .expect("65 samples");
            let control_mean = 0.9 * ref_mean_y;
            let adjust = |moments: &OnlineCovariance| {
                let [mean_x, mean_y, variance_x, variance_y, covariance] = values(moments);
                apply_control_variate(
                    mean_x,
                    variance_x,
                    mean_y,
                    variance_y,
                    covariance,
                    control_mean,
                    moments.get_count(),
                )
                .expect("valid paired moments")
            };
            let actual_adjusted = adjust(&actual);
            let reference_adjusted = adjust(&reference);
            assert!(((actual_adjusted.mean - reference_adjusted.mean) / quantity).abs() <= 1e-10);
            let actual_variance = actual.get_count() as f64 * actual_adjusted.stderr.powi(2);
            let reference_variance =
                reference.get_count() as f64 * reference_adjusted.stderr.powi(2);
            assert!(((actual_variance - reference_variance) / quantity.powi(2)).abs() <= 1e-10);
            let actual_mean_x = actual
                .get_mean_x()
                .expect("finite mean_x")
                .expect("65 samples");
            assert!(actual_adjusted.mean < actual_mean_x);
        }
    }

    #[test]
    fn asian_pair_rejects_incompatible_requests_and_invalid_configuration() {
        let gbm = process();
        let arithmetic = payoff(OptionType::Call, 1.0, AveragingMethod::Arithmetic);
        let geometric = payoff(OptionType::Call, 1.0, AveragingMethod::Geometric);
        let base = config(35);
        let error = PathDependentPricer::new(base.clone())
            .price_asian_pair(
                &gbm,
                100.0,
                grid(),
                &geometric,
                Currency::USD,
                DISCOUNT_FACTOR,
            )
            .expect_err("geometric target is not an arithmetic/control pair");
        assert!(error.to_string().contains("arithmetic"), "{error}");

        let mut full_capture = base.clone();
        full_capture.capture = Some(PathRequest::all());
        let mut sample_capture = base.clone();
        sample_capture.capture = Some(PathRequest::sample(4, 17));
        for (config, n) in [(full_capture, 35), (sample_capture, 4)] {
            let (moments, capture) = PathDependentPricer::new(config)
                .price_asian_pair(
                    &gbm,
                    100.,
                    grid(),
                    &arithmetic,
                    Currency::USD,
                    DISCOUNT_FACTOR,
                )
                .expect("target and control paths");
            let paths = capture.unwrap().paths.unwrap();
            assert_eq!(paths.paths.len(), n);
            assert!(paths.paths.iter().all(|path| path.control.is_some()));
            let mut retained = OnlineCovariance::new();
            for path in &paths.paths {
                retained.update(path.pv, path.control.unwrap()).unwrap();
            }
            if n == 35 {
                assert_moments_close(&moments, &retained, 1.);
            } else {
                assert_eq!(moments.get_count(), 35);
            }
        }
        let mut zero_chunk = base.clone();
        zero_chunk.chunk_size = 0;
        let mut zero_step_density = base.clone();
        zero_step_density.steps_per_year = 0.0;
        let mut nonfinite_step_density = base.clone();
        nonfinite_step_density.steps_per_year = f64::NAN;
        for (config, expected_message) in [
            (config(0), "num_paths"),
            (config(1), "num_paths"),
            (config(MAX_NUM_PATHS + 1), "maximum"),
            (zero_chunk, "chunk_size"),
            (zero_step_density, "steps_per_year"),
            (nonfinite_step_density, "steps_per_year"),
            (base.with_antithetic(true), "antithetic"),
        ] {
            let error = PathDependentPricer::new(config)
                .price_asian_pair(
                    &gbm,
                    100.0,
                    grid(),
                    &arithmetic,
                    Currency::USD,
                    DISCOUNT_FACTOR,
                )
                .expect_err("invalid paired request must fail");
            assert!(error.to_string().contains(expected_message), "{error}");
        }
    }

    #[test]
    fn asian_pair_preserves_runtime_and_payoff_errors() {
        let gbm = process();
        let arithmetic = payoff(OptionType::Call, 1.0, AveragingMethod::Arithmetic);
        let pricer = PathDependentPricer::new(config(35));
        let schedule_error = pricer
            .price_asian_pair(
                &gbm,
                100.0,
                TimeGrid::uniform(1.0, 4).expect("short grid"),
                &arithmetic,
                Currency::USD,
                DISCOUNT_FACTOR,
            )
            .expect_err("fixing step 5 must not silently disappear");
        assert!(schedule_error.to_string().contains("event at step 5"));
        for discount_factor in [-1.0, f64::NAN, f64::INFINITY] {
            let error = pricer
                .price_asian_pair(
                    &gbm,
                    100.0,
                    grid(),
                    &arithmetic,
                    Currency::USD,
                    discount_factor,
                )
                .expect_err("invalid discount factor");
            assert!(error.to_string().contains("discount_factor"), "{error}");
        }
        for spot in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                pricer
                    .price_asian_pair(
                        &gbm,
                        spot,
                        grid(),
                        &arithmetic,
                        Currency::USD,
                        DISCOUNT_FACTOR,
                    )
                    .is_err(),
                "a fixing must reject nonfinite spot"
            );
        }
        assert!(
            Asian::with_history(
                OptionType::Call,
                100.0,
                1.0,
                AveragingMethod::Arithmetic,
                Vec::new(),
                &[f64::INFINITY],
            )
            .is_err(),
            "nonfinite observed levels must fail during preparation"
        );
    }

    #[test]
    fn geometric_asian_antithetic_pricing_remains_available() {
        let gbm = process();
        for option_type in [OptionType::Call, OptionType::Put] {
            let geometric = payoff(option_type, 1.0, AveragingMethod::Geometric);
            for parallel in [false, true] {
                let result = PathDependentPricer::new(
                    config(31).with_parallel(parallel).with_antithetic(true),
                )
                .price(
                    &gbm,
                    100.0,
                    grid(),
                    &geometric,
                    Currency::USD,
                    DISCOUNT_FACTOR,
                )
                .expect("ordinary geometric antithetic price");
                assert_eq!(result.estimate.num_paths, 31);
                assert_eq!(result.estimate.num_simulated_paths, 62);
                assert_eq!(result.estimate.mean.currency(), Currency::USD);
                assert!(
                    result.estimate.mean.amount().is_finite()
                        && result.estimate.mean.amount() > 0.0
                );
                assert!(
                    result
                        .estimate
                        .stderr
                        .expect("Philox standard error")
                        .is_finite()
                );
            }
        }
    }

    #[test]
    fn streaming_lrm_preserves_captured_quantiles_and_serial_parallel_bit_identity() {
        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.25).expect("valid GBM"));
        let uniform_grid = TimeGrid::uniform(1.0, 12).expect("uniform grid");
        let asian = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            (1..=12).collect(),
        )
        .expect("valid arithmetic Asian payoff");
        let serial_cfg = PathDependentPricerConfig::new(256)
            .with_seed(0xA51A_0042)
            .with_parallel(false)
            .with_antithetic(false);
        let parallel_cfg = serial_cfg.clone().with_parallel(true);

        let lrm_serial = PathDependentPricer::new(serial_cfg.clone())
            .price_with_lrm_greeks_from_payoff(
                &gbm,
                100.0,
                uniform_grid.clone(),
                &asian,
                Currency::USD,
                DISCOUNT_FACTOR,
            )
            .expect("serial streaming LRM");
        let lrm_parallel = PathDependentPricer::new(parallel_cfg)
            .price_with_lrm_greeks_from_payoff(
                &gbm,
                100.0,
                uniform_grid.clone(),
                &asian,
                Currency::USD,
                DISCOUNT_FACTOR,
            )
            .expect("parallel streaming LRM");

        // Serial vs parallel must be bit-identical across price, quantiles, delta, and vega.
        assert_eq!(
            lrm_serial.price.mean.amount().to_bits(),
            lrm_parallel.price.mean.amount().to_bits()
        );
        assert_eq!(
            lrm_serial
                .price
                .stderr
                .expect("Philox standard error")
                .to_bits(),
            lrm_parallel
                .price
                .stderr
                .expect("Philox standard error")
                .to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.median.to_bits(),
            lrm_parallel.price_distribution.median.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.percentile_25.to_bits(),
            lrm_parallel.price_distribution.percentile_25.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.percentile_75.to_bits(),
            lrm_parallel.price_distribution.percentile_75.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.min.to_bits(),
            lrm_parallel.price_distribution.min.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.max.to_bits(),
            lrm_parallel.price_distribution.max.to_bits()
        );
        assert_eq!(
            lrm_serial.delta.mean.to_bits(),
            lrm_parallel.delta.mean.to_bits()
        );
        assert_eq!(
            lrm_serial.delta.stderr.to_bits(),
            lrm_parallel.delta.stderr.to_bits()
        );
        assert_eq!(
            lrm_serial.vega.mean.to_bits(),
            lrm_parallel.vega.mean.to_bits()
        );
        assert_eq!(
            lrm_serial.vega.stderr.to_bits(),
            lrm_parallel.vega.stderr.to_bits()
        );

        let paired = PathDependentPricer::new(serial_cfg.clone().with_antithetic(true))
            .price_with_lrm_greeks_from_payoff(
                &gbm,
                100.0,
                uniform_grid.clone(),
                &asian,
                Currency::USD,
                DISCOUNT_FACTOR,
            )
            .expect("paired streaming LRM");
        assert_eq!(paired.price_distribution.count, 256);
        assert_eq!(paired.price.num_simulated_paths, 512);
        let mut serialized = serde_json::to_value(&paired).unwrap();
        type Greeks = crate::monte_carlo::greeks::lrm::LrmGreeks;
        assert!(serde_json::from_value::<Greeks>(serialized.clone()).is_ok());
        serialized["price_distribution"]["count"] = 512.into();
        assert!(serde_json::from_value::<Greeks>(serialized).is_err());

        // Without pairing each full-price estimator is one physical path.
        let captured = PathDependentPricer::new(PathDependentPricerConfig {
            capture: Some(crate::capture::PathRequest::all()),
            ..serial_cfg
        })
        .price(
            &gbm,
            100.0,
            uniform_grid,
            &asian,
            Currency::USD,
            DISCOUNT_FACTOR,
        )
        .expect("captured reference pricing");
        let sample = captured
            .capture
            .unwrap()
            .paths
            .unwrap()
            .distribution
            .unwrap();
        assert_eq!(lrm_serial.price_distribution.population, "estimator_groups");
        assert_eq!(
            lrm_serial.price_distribution.count,
            lrm_serial.price.num_paths
        );
        assert_eq!(lrm_serial.price_distribution.currency, Currency::USD);
        assert_eq!(
            lrm_serial.price.mean.amount().to_bits(),
            captured.estimate.mean.amount().to_bits()
        );
        assert_eq!(
            lrm_serial
                .price
                .stderr
                .expect("Philox standard error")
                .to_bits(),
            captured
                .estimate
                .stderr
                .expect("Philox standard error")
                .to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.median.to_bits(),
            sample.median.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.percentile_25.to_bits(),
            sample.percentile_25.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.percentile_75.to_bits(),
            sample.percentile_75.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.min.to_bits(),
            sample.min.to_bits()
        );
        assert_eq!(
            lrm_serial.price_distribution.max.to_bits(),
            sample.max.to_bits()
        );
    }
}
