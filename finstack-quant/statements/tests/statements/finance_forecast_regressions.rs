//! Forecast counterexamples from the quantitative finance review.
//!
//! Seeded levels below were prepared separately with Python hashlib (canonical
//! c1 SHA-256 stream key v1), O'Neill PCG XSL-RR 128/64 and Box–Muller.
//! The unit-normal controls use the first two words as radius and angle.
//! Comparisons allow only the indicated binary floating-point roundoff.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::math::stats::{correlation, mean_var, variance};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::evaluator::MonteCarloConfig;
use finstack_quant_statements::types::SeasonalMode;
use finstack_quant_statements::types::{FinancialModelSpec, ForecastMethod, ForecastSpec};
use finstack_quant_statements::types::{ForecastFadeShape, ForecastTrendMethod};
use serde_json::json;

fn quarter(index: u8) -> PeriodId {
    PeriodId::quarter(2025, index).unwrap()
}

fn forecast_model(base: f64, forecast: ForecastSpec) -> FinancialModelSpec {
    {
        let mut model_builder = ModelBuilder::new("forecast-regression");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value("x", &[(quarter(1), base.into())]);
        model_builder.forecast("x", forecast);
        model_builder.build().unwrap()
    }
}

/// An override key is the canonical text of its period: another spelling of
/// the same period is rejected when the specification is validated, so two
/// keys can never name one period.
#[test]
fn override_keys_are_canonical_period_identifiers() {
    let keyed = |spelling: &str| {
        ForecastSpec::from_params(
            ForecastMethod::Override,
            [("overrides".into(), json!({spelling: 200.0}))]
                .into_iter()
                .collect(),
        )
        .unwrap()
    };
    let canonical = PeriodId::month(2025, 2).unwrap().to_string();
    assert!(keyed(&canonical).validate().is_ok());
    for spelling in ["2025m02", " 2025M02 ", "2025q2", "not-a-period"] {
        let error = keyed(spelling).validate().unwrap_err();
        assert!(
            error.to_string().contains("canonical"),
            "{spelling}: {error}"
        );
    }
}

#[test]
fn multiplicative_forecast_rejects_between_observation_trend_crossing() {
    // All observations are positive, but endpoint trend extrapolation crosses
    // zero between observations. Ratios against that trend previously produced
    // negative revenue forecasts (-16.93, 106.92, -21.30).
    let model = forecast_model(
        10.0,
        ForecastSpec::seasonal(
            vec![1.0, 1.0, 1.0, 1.0, 10.0, 10.0, 10.0, 10.0],
            4,
            SeasonalMode::Multiplicative,
        ),
    );
    let error = Evaluator::new().evaluate(&model).unwrap_err();
    assert!(error.to_string().contains("crosses or touches zero"));
    assert!(error.to_string().contains("additive"));
}

#[test]
fn forecast_bounds_preserve_missing_observations_and_warnings() {
    for bounds in [
        vec![("min", 0.0)],
        vec![("max", 100.0)],
        vec![("min", 0.0), ("max", 100.0)],
    ] {
        let mut forecast = ForecastSpec::forward_fill();
        for (key, value) in bounds {
            forecast = forecast.with_param(key, json!(value)).unwrap();
        }
        let mut model_builder = ModelBuilder::new("forecast-regression");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value("x", &[(quarter(1), f64::NAN.into())]);
        model_builder.forecast("x", forecast);
        let error = model_builder
            .build()
            .expect_err("a non-finite observation is not admitted");
        assert!(error.to_string().contains("non-finite"), "{error}");
    }
}

/// A typed specification cannot be given a malformed optional parameter:
/// the wrong JSON type is rejected when the parameter is set.
#[test]
fn malformed_optional_forecast_parameters_cannot_be_constructed() {
    let seasonal = ForecastSpec::seasonal(vec![100.0; 8], 4, SeasonalMode::Additive);
    let trend = ForecastSpec::time_series(vec![90.0, 100.0], ForecastTrendMethod::Linear);
    let normal = ForecastSpec::normal(0.0, 1.0, 42);
    for (spec, key, value) in [
        (seasonal, "growth", json!("0.1")),
        (trend, "method", json!(true)),
        (normal.clone(), "correlation_with", json!(1)),
        (normal, "correlation", json!("0.5")),
    ] {
        let error = spec.with_param(key, value).expect_err(key);
        assert!(error.to_string().contains(key), "{key}: {error}");
    }
}

#[test]
fn correlated_forecasts_reject_malformed_optional_parameters() {
    // A typed specification cannot hold a malformed parameter at all.
    let error = ForecastSpec::normal(0.0, 1.0, 42)
        .with_param("correlation_with", json!("peer"))
        .unwrap()
        .with_param("correlation", json!(0.5))
        .unwrap()
        .with_param("max", json!("150"))
        .unwrap_err();
    assert!(error.to_string().contains("max"), "{error}");
}

#[test]
fn extreme_season_lengths_fail_before_allocation() {
    // A season the history cannot cover twice is a static error, raised
    // before anything is sized by the season length.
    for length in [u64::MAX, u64::from(u32::MAX) + 5] {
        let forecast = ForecastSpec::seasonal(vec![100.0; 8], 4, SeasonalMode::Additive)
            .with_param("season_length", json!(length))
            .unwrap();
        let error = forecast.validate().unwrap_err();
        assert!(
            error.to_string().contains("two complete seasons"),
            "{error}"
        );
    }
}

#[test]
fn a_moving_average_of_extreme_finite_levels_is_representable() {
    let mut forecast = ForecastSpec::time_series(vec![1e308, 1e308], ForecastTrendMethod::Linear);
    forecast = forecast
        .clone()
        .with_param("method", json!("moving_average"))
        .unwrap();
    forecast = forecast.clone().with_param("window", json!(2)).unwrap();
    forecast = forecast.clone().with_param("max", json!(100.0)).unwrap();
    let model = forecast_model(1e308, forecast);
    // The mean of two levels of 1e308 is 1e308: the window is accumulated
    // on scaled values, so its partial sum does not overflow. The bound then
    // clips the published level.
    let result = Evaluator::new().evaluate(&model).unwrap();
    assert_eq!(result.get("x", &quarter(2)), Some(100.0));
}

#[test]
fn fades_between_finite_opposite_extremes_remain_finite() {
    for exponential in [false, true] {
        let mut forecast = ForecastSpec::fade_to_target(-1e308, ForecastFadeShape::Linear);
        if exponential {
            forecast = forecast
                .clone()
                .with_param("shape", json!("exponential"))
                .unwrap();
            forecast = forecast
                .clone()
                .with_param("half_life", json!(1.0))
                .unwrap();
        }
        let model = forecast_model(1e308, forecast);
        let result = Evaluator::new().evaluate(&model).unwrap();
        for index in 2..=4 {
            let value = result.get("x", &quarter(index)).unwrap();
            assert!(value.is_finite());
            assert!((-1e308..=1e308).contains(&value));
        }
        if exponential {
            assert_eq!(result.get("x", &quarter(2)), Some(0.0));
        } else {
            assert_eq!(result.get("x", &quarter(4)), Some(-1e308));
        }
    }
}

/// A seed is an exact unsigned 64-bit integer. Neighbouring seeds above
/// 2^53, which a float cannot tell apart, draw different paths.
#[test]
fn seeds_are_exact_above_two_to_the_53() {
    let path = |seed: u64| {
        let model = forecast_model(100.0, ForecastSpec::normal(0.0, 1.0, seed));
        let result = Evaluator::new().evaluate(&model).unwrap();
        result.get("x", &quarter(4)).unwrap()
    };
    for (seed, expected) in [
        (9_007_199_254_740_992, 99.05444919819291),
        (9_007_199_254_740_993, 101.43904952003238),
        (u64::MAX, 102.31438497967123),
    ] {
        let actual = path(seed);
        assert!((actual - expected).abs() < 1e-12);
        assert_eq!(path(seed), actual);
    }

    let spec = ForecastSpec::normal(0.0, 1.0, 42);
    // A float seed, and one beyond u64, are not seeds.
    for bad in [
        json!(42.0),
        json!(u64::MAX as f64),
        json!("18446744073709551616"),
    ] {
        assert!(spec.clone().with_param("seed", bad).is_err());
    }
}

const SHOCK_CHAIN_METRICS: [&str; 3] = ["peer", "follower", "child"];

fn shock_chain_model(method: ForecastMethod, tiny: bool, rho: f64) -> FinancialModelSpec {
    let sigma = if tiny { 1e-20 } else { 0.1 };
    let peer = match method {
        ForecastMethod::Normal => ForecastSpec::normal(0.0, sigma, 42),
        ForecastMethod::LogNormal => ForecastSpec::log_normal(0.0, sigma, 42),
        _ => ForecastSpec::mean_reverting(if tiny { 1e16 } else { 100.0 }, 0.1, sigma, 42),
    };
    chain_with_peer(peer, &[(quarter(1), if tiny { 1e16 } else { 100.0 })], rho)
}

fn chain_with_peer(
    peer: ForecastSpec,
    observations: &[(PeriodId, f64)],
    rho: f64,
) -> FinancialModelSpec {
    let mut follower = ForecastSpec::normal(0.0, 1.0, 19);
    follower = follower
        .clone()
        .with_param("correlation_with", json!("peer"))
        .unwrap();
    follower = follower
        .clone()
        .with_param("correlation", json!(rho))
        .unwrap();
    let mut child = ForecastSpec::normal(0.0, 1.0, 23);
    child = child
        .clone()
        .with_param("correlation_with", json!("follower"))
        .unwrap();
    child = child.clone().with_param("correlation", json!(0.6)).unwrap();
    let mut builder = ModelBuilder::new("direct-shocks");
    builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
    builder.value_scalar("peer", observations);
    builder.forecast("peer", peer);
    let mut mixed = builder.mixed("follower");
    mixed.values(&[(quarter(1), 100.0.into())]);
    mixed.formula("peer * 0 + 100").unwrap();
    mixed.forecast(follower);
    builder = mixed.build().unwrap();
    let mut mixed = builder.mixed("child");
    mixed.values(&[(quarter(1), 100.0.into())]);
    mixed.formula("follower * 0 + 100").unwrap();
    mixed.forecast(child);
    builder = mixed.build().unwrap();
    builder.build().unwrap()
}

fn metric_paths(
    results: &finstack_quant_statements::evaluator::MonteCarloResults,
    metric: &str,
) -> Vec<f64> {
    use finstack_quant_core::table::TableColumnData;
    assert!(results.incomplete.is_none());
    assert!(results.n_paths > 0);
    assert!(!results.forecast_periods.is_empty());
    let table = results.path_data.as_ref().expect("path data");
    table.validate().expect("equally sized path columns");
    let column = |name| &table.column(name).expect("path column").data;
    let (
        TableColumnData::UInt32(ids),
        TableColumnData::String(dates),
        TableColumnData::String(metrics),
        TableColumnData::Float64(values),
    ) = (
        column("path_id"),
        column("period"),
        column("metric"),
        column("value"),
    )
    else {
        panic!("path table shape")
    };
    let periods: Vec<_> = results
        .forecast_periods
        .iter()
        .map(ToString::to_string)
        .collect();
    let mut rows = metrics
        .iter()
        .enumerate()
        .filter(|(_, name)| name.as_str() == metric);
    let mut levels = Vec::new();
    for path in 0..results.n_paths {
        for period in &periods {
            let (i, _) = rows.next().expect("missing metric observation");
            assert_eq!(ids[i] as usize, path);
            assert_eq!(&dates[i], period);
            levels.push(values[i]);
        }
    }
    assert!(rows.next().is_none(), "duplicate rows for {metric}");
    levels
}

#[test]
fn rounded_peer_levels_preserve_correlated_paths_and_chains() {
    let config = MonteCarloConfig::new(32, 7, SHOCK_CHAIN_METRICS).with_path_data(true);
    for method in [
        ForecastMethod::Normal,
        ForecastMethod::LogNormal,
        ForecastMethod::MeanReverting,
    ] {
        // Seed 7, path 0, Q2. The child has 0.6 correlation to the follower.
        for (rho, follower, child) in [
            (-1., 99.38633476550494, 99.11955179110609),
            (0., 99.65227148398262, 99.27911382219268),
            (0.6, 100.09001632788312, 99.54176072853299),
            (1., 100.61366523449506, 99.85595007250015),
        ] {
            let baseline = Evaluator::new()
                .evaluate_monte_carlo(&shock_chain_model(method, false, rho), &config, None)
                .unwrap();
            let rounded = Evaluator::new()
                .evaluate_monte_carlo(&shock_chain_model(method, true, rho), &config, None)
                .unwrap();
            for run in [&baseline, &rounded] {
                assert_eq!(run.n_paths, 32);
                assert_eq!(run.forecast_periods, [quarter(2), quarter(3), quarter(4)]);
                for (metric, expected) in [("follower", follower), ("child", child)] {
                    let value = metric_paths(run, metric)[0];
                    assert!((value - expected).abs() < 1e-12, "{metric} {rho}: {value}");
                }
            }
            // The lognormal level is restored from its logarithm.
            assert!(
                metric_paths(&rounded, "peer")
                    .iter()
                    .all(|v| (*v - 1e16).abs() < 1e4)
            );
            for metric in ["follower", "child"] {
                assert_eq!(
                    metric_paths(&rounded, metric),
                    metric_paths(&baseline, metric),
                    "{method:?}, rho={rho}, {metric}"
                );
            }
        }
    }
}

#[test]
fn clipping_and_explicit_overrides_preserve_latent_correlated_paths() {
    let peer = ForecastSpec::normal(0.0, 1e-20, 42);
    let clipped = peer
        .clone()
        .with_param("min", json!(100.0))
        .unwrap()
        .with_param("max", json!(100.0))
        .unwrap();
    let config = MonteCarloConfig::new(32, 7, SHOCK_CHAIN_METRICS).with_path_data(true);
    let run = |model| {
        let results = Evaluator::new()
            .evaluate_monte_carlo(&model, &config, None)
            .unwrap();
        assert_eq!(results.n_paths, 32);
        assert_eq!(
            results.forecast_periods,
            [quarter(2), quarter(3), quarter(4)]
        );
        // Path 0, seed 7. Both links have correlation 0.6 despite the
        // published peer level being clipped or explicitly supplied.
        for (metric, levels) in [
            (
                "follower",
                [100.09001632788312, 100.37039811346443, 99.18938893845956],
            ),
            (
                "child",
                [99.54176072853299, 99.82342924282658, 99.45452649968324],
            ),
        ] {
            let values = metric_paths(&results, metric);
            for (actual, expected) in values[..3].iter().zip(levels) {
                assert!((actual - expected).abs() < 1e-12);
            }
        }
        results
    };
    let baseline = run(chain_with_peer(peer.clone(), &[(quarter(1), 1e16)], 0.6));
    let bounded = run(chain_with_peer(clipped, &[(quarter(1), 1e16)], 0.6));
    let explicit = run(chain_with_peer(
        peer,
        &[(quarter(1), 1e16), (quarter(3), 200.)],
        0.6,
    ));
    assert!(metric_paths(&bounded, "peer").iter().all(|x| *x == 100.));
    assert!(
        metric_paths(&explicit, "peer")
            .as_chunks::<3>()
            .0
            .iter()
            .all(|levels| levels[1] == 200.)
    );
    for variant in [&bounded, &explicit] {
        for metric in ["follower", "child"] {
            assert_eq!(
                metric_paths(variant, metric),
                metric_paths(&baseline, metric)
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn direct_shocks_have_identical_serial_and_parallel_wire_results() {
    let model = shock_chain_model(ForecastMethod::LogNormal, true, 0.6);
    let config = MonteCarloConfig::new(64, 7, SHOCK_CHAIN_METRICS).with_path_data(true);
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                serde_json::to_value(
                    Evaluator::new()
                        .evaluate_monte_carlo(&model, &config, None)
                        .unwrap(),
                )
                .unwrap()
            })
    };
    assert_eq!(run(1), run(4));
}

/// Stochastic nodes with no configured correlation are independent on every
/// path. Sharing one RNG increment across the nodes of a path left fixed
/// node pairs correlated at about 0.07 (`ebitda`/`tax` at step 5).
#[test]
fn uncorrelated_nodes_draw_independent_shocks_on_each_path() {
    let names = [
        "ebitda",
        "tax",
        "sga",
        "utilities",
        "arr",
        "wages",
        "capex",
        "revenue",
        "cogs",
        "opex",
    ];
    let paths = 20_000_usize;
    // Five standard errors: with 675 comparisons per run a false alarm has
    // probability below 1e-3.
    let bound = 0.035355339059327376;
    for (config_seed, distinct_node_seeds) in [(7, false), (2024, false), (7, true), (2024, true)] {
        let mut builder = ModelBuilder::new("mc-independence");
        builder.periods("2025Q1..2028Q4", Some("2025Q1")).unwrap();
        let seeds = if distinct_node_seeds {
            [1000, 1017, 1034, 1051, 1068, 1085, 1102, 1119, 1136, 1153]
        } else {
            [42; 10]
        };
        for (id, node_seed) in names.into_iter().zip(seeds) {
            builder.value(id, &[(quarter(1), 0.0.into())]);
            // Full reversion to zero with unit volatility: the level is the shock.
            builder.forecast(id, ForecastSpec::mean_reverting(0.0, 1.0, 1.0, node_seed));
        }
        let results = Evaluator::new()
            .evaluate_monte_carlo(
                &builder.build().unwrap(),
                &MonteCarloConfig::new(paths, config_seed, names).with_path_data(true),
                None,
            )
            .unwrap();
        let series: Vec<Vec<f64>> = names
            .iter()
            .map(|name| metric_paths(&results, name))
            .collect();
        assert_eq!(results.n_paths, paths);
        assert_eq!(results.forecast_periods.len(), 15);
        let steps = 15;
        for first in 0..names.len() {
            for second in first + 1..names.len() {
                for step in 0..steps {
                    let at_step = |values: &[f64]| -> Vec<f64> {
                        values.iter().skip(step).step_by(steps).copied().collect()
                    };
                    let r = correlation(&at_step(&series[first]), &at_step(&series[second]))
                        .unwrap()
                        .expect("paired draws");
                    assert!(
                        r.abs() < bound,
                        "seed {config_seed}, distinct node seeds {distinct_node_seeds}: \
                         {}/{} step {} correlation {r:.4}",
                        names[first],
                        names[second],
                        step + 1
                    );
                }
            }
        }
    }
}

/// A zero correlation leaves a node's paths exactly as they are without any
/// configured correlation.
#[test]
fn zero_correlation_keeps_the_uncorrelated_draws() {
    let model = |correlated: bool| {
        let mut node = ForecastSpec::normal(0.0, 1.0, 19);
        if correlated {
            node = node
                .clone()
                .with_param("correlation_with", json!("peer"))
                .unwrap();
            node = node.clone().with_param("correlation", json!(0.0)).unwrap();
        }
        let mut builder = ModelBuilder::new("zero-correlation");
        builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        builder.value("node", &[(quarter(1), 100.0.into())]);
        builder.forecast("node", node);
        builder.value("peer", &[(quarter(1), 100.0.into())]);
        builder.forecast("peer", ForecastSpec::normal(0.0, 1.0, 42));
        builder.build().unwrap()
    };
    let config = MonteCarloConfig::new(64, 7, ["node", "peer"]).with_path_data(true);
    let paths = |correlated: bool| {
        let results = Evaluator::new()
            .evaluate_monte_carlo(&model(correlated), &config, None)
            .unwrap();
        assert_eq!(results.n_paths, 64);
        assert_eq!(
            results.forecast_periods,
            [quarter(2), quarter(3), quarter(4)]
        );
        let values = metric_paths(&results, "node");
        assert!((values[0] - 102.01579388162747).abs() < 1e-12);
        values
    };
    assert_eq!(paths(true), paths(false));
}

// STATEMENTS-EVALUATION-005 qualification: one forecast suffix per node, an
// explicit start level or the slot before the suffix as base, and bounds on
// published outputs only.

fn growth_model(
    forecast: ForecastSpec,
    actual: Option<f64>,
    explicit: &[(u8, f64)],
) -> FinancialModelSpec {
    let mut builder = ModelBuilder::new("suffix");
    builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
    let values: Vec<_> = actual
        .map(|value| (quarter(1), value))
        .into_iter()
        .chain(
            explicit
                .iter()
                .map(|(index, value)| (quarter(*index), *value)),
        )
        .collect();
    builder.value_scalar("x", &values);
    builder.forecast("x", forecast);
    builder.build().unwrap()
}

#[test]
fn an_explicit_value_mid_suffix_does_not_change_the_recurrence() {
    let plain = Evaluator::new()
        .evaluate(&growth_model(ForecastSpec::growth(0.1), Some(100.0), &[]))
        .unwrap();
    let overridden = Evaluator::new()
        .evaluate(&growth_model(
            ForecastSpec::growth(0.1),
            Some(100.0),
            &[(3, 999.0)],
        ))
        .unwrap();
    // Q3 publishes the explicit value; Q4 continues the raw recurrence
    // 100 x 1.1^3, not 999 x 1.1.
    assert_eq!(overridden.get("x", &quarter(3)), Some(999.0));
    for (index, expected) in [(2, 110.), (3, 121.), (4, 133.1)] {
        assert!((plain.get("x", &quarter(index)).unwrap() - expected).abs() < 1e-9);
    }
    for (index, expected) in [(2, 110.), (4, 133.1)] {
        assert!((overridden.get("x", &quarter(index)).unwrap() - expected).abs() < 1e-9);
    }

    // The same holds for a seasonal phase and a stochastic draw sequence.
    // Centered four-slot seasonal trend ends at 26.375. The normal
    // walk uses the fixed seed 11 on x and a standard deviation of five.
    for (forecast, levels) in [
        (
            ForecastSpec::seasonal(
                vec![10.0, 20.0, 30.0, 40.0, 11.0, 21.0, 31.0, 41.0],
                4,
                SeasonalMode::Additive,
            ),
            [11.75, 21.5, 31.25],
        ),
        (
            ForecastSpec::normal(0.0, 5.0, 11),
            [98.15548120231115, 102.43557613941718, 104.02257386197738],
        ),
    ] {
        let plain = Evaluator::new()
            .evaluate(&growth_model(forecast.clone(), Some(100.0), &[]))
            .unwrap();
        let overridden = Evaluator::new()
            .evaluate(&growth_model(forecast, Some(100.0), &[(2, 1.0)]))
            .unwrap();
        assert_eq!(overridden.get("x", &quarter(2)), Some(1.));
        for (index, expected) in [2, 3, 4].into_iter().zip(levels) {
            let value = plain.get("x", &quarter(index)).unwrap();
            assert!((value - expected).abs() < 1e-12, "Q{index}: {value}");
            if index != 2 {
                assert!((overridden.get("x", &quarter(index)).unwrap() - expected).abs() < 1e-12);
                assert_eq!(overridden.get("x", &quarter(index)), Some(value));
            }
        }
    }
}

#[test]
fn the_base_is_the_start_level_or_the_slot_before_the_suffix() {
    use finstack_quant_statements::evaluator::UnavailableReason;
    // The slot before the suffix holds no value: the forecast is unavailable
    // with a reason, not an error and not zero.
    let missing = Evaluator::new()
        .evaluate(&growth_model(ForecastSpec::growth(0.1), None, &[]))
        .unwrap();
    for index in [2, 3, 4] {
        let cell = missing.get_cell("x", &quarter(index)).unwrap();
        assert_eq!(cell.reason, Some(UnavailableReason::MissingForecastBase));
    }
    // An explicit value inside the suffix is still published.
    let published = Evaluator::new()
        .evaluate(&growth_model(ForecastSpec::growth(0.1), None, &[(3, 7.0)]))
        .unwrap();
    assert_eq!(published.get("x", &quarter(3)), Some(7.0));
    assert_eq!(
        published.get_cell("x", &quarter(4)).unwrap().reason,
        Some(UnavailableReason::MissingForecastBase)
    );

    // A selected start level is the base, with or without a preceding value.
    let start = ForecastSpec::growth(0.1)
        .with_param("start", json!(200.0))
        .unwrap();
    for actual in [None, Some(100.0)] {
        let result = Evaluator::new()
            .evaluate(&growth_model(start.clone(), actual, &[]))
            .unwrap();
        assert!((result.get("x", &quarter(2)).unwrap() - 220.0).abs() < 1e-9);
        assert!((result.get("x", &quarter(4)).unwrap() - 266.2).abs() < 1e-9);
    }
    assert!(
        ForecastSpec::growth(0.1)
            .with_param("start", json!(f64::NAN))
            .is_err()
    );
}

#[test]
fn bounds_clip_published_outputs_and_do_not_feed_the_next_step() {
    use finstack_quant_statements::evaluator::EvalWarning;
    // Growth of -50% from 100: raw 50, 25, 12.5. A floor of 30 clips Q3 and
    // Q4; if clipping fed the recurrence, Q4 would be 15, then floored at 30
    // from a different raw value.
    let floored = ForecastSpec::growth(-0.5)
        .with_param("min", json!(30.0))
        .unwrap();
    let result = Evaluator::new()
        .evaluate(&growth_model(floored, Some(100.0), &[]))
        .unwrap();
    assert_eq!(result.get("x", &quarter(2)), Some(50.0));
    assert_eq!(result.get("x", &quarter(3)), Some(30.0));
    assert_eq!(result.get("x", &quarter(4)), Some(30.0));
    let clipped: Vec<(PeriodId, f64, f64)> = result
        .meta
        .warnings
        .iter()
        .filter_map(|warning| match warning {
            EvalWarning::ForecastClipped {
                node_id,
                period,
                raw,
                published,
            } if node_id == "x" => Some((*period, *raw, *published)),
            _ => None,
        })
        .collect();
    assert_eq!(
        clipped,
        [(quarter(3), 25.0, 30.0), (quarter(4), 12.5, 30.0)],
        "each clip records the raw level the recurrence kept"
    );
}

// --- C3: deterministic forecasts and fades (STATEMENTS-EVALUATION-006) ---

#[test]
fn growth_below_minus_one_hundred_percent_flips_the_sign() {
    // -100% gives zero and stays there.
    let zero = Evaluator::new()
        .evaluate(&growth_model(ForecastSpec::growth(-1.0), Some(100.0), &[]))
        .unwrap();
    for index in [2, 3, 4] {
        assert_eq!(zero.get("x", &quarter(index)), Some(0.0));
    }
    // -150% multiplies by -0.5 each period: -50, 25, -12.5.
    let flipped = Evaluator::new()
        .evaluate(&growth_model(ForecastSpec::growth(-1.5), Some(100.0), &[]))
        .unwrap();
    for (index, expected) in [(2, -50.0), (3, 25.0), (4, -12.5)] {
        assert_eq!(flipped.get("x", &quarter(index)), Some(expected));
    }
    // The same recurrence on a negative level and through a curve.
    let curve = Evaluator::new()
        .evaluate(&growth_model(
            ForecastSpec::curve(vec![-2.0, 0.5, -1.0]),
            Some(-40.0),
            &[],
        ))
        .unwrap();
    for (index, expected) in [(2, 40.0), (3, 60.0), (4, 0.0)] {
        assert_eq!(curve.get("x", &quarter(index)), Some(expected));
    }
}

#[test]
fn override_slots_before_the_first_key_carry_the_base_or_are_unavailable() {
    use finstack_quant_statements::evaluator::UnavailableReason;
    let keyed = || ForecastSpec::overrides([(quarter(3), 130.0)].into_iter().collect());
    // With a base, the leading slot carries it; the key is carried after.
    let based = Evaluator::new()
        .evaluate(&growth_model(keyed(), Some(100.0), &[]))
        .unwrap();
    for (index, expected) in [(2, 100.0), (3, 130.0), (4, 130.0)] {
        assert_eq!(based.get("x", &quarter(index)), Some(expected));
    }
    // Without one, the leading slot is unavailable with a reason and the
    // keyed levels are still published.
    let unbased = Evaluator::new()
        .evaluate(&growth_model(keyed(), None, &[]))
        .unwrap();
    assert_eq!(
        unbased.get_cell("x", &quarter(2)).unwrap().reason,
        Some(UnavailableReason::MissingForecastBase)
    );
    for index in [3, 4] {
        assert_eq!(unbased.get("x", &quarter(index)), Some(130.0));
    }
}

#[test]
fn geometric_fade_is_representable_when_the_endpoint_ratio_is_not() {
    // 1e-200 to 1e200 over three periods: the ratio 1e400 overflows, the
    // levels 1e-200 x 10^(400 t / 3) do not.
    for (base, target, middle) in [
        (1e-200, 1e200, [2.154434690031884e-67, 4.641588833612779e66]),
        (1e200, 1e-200, [4.641588833612779e66, 2.154434690031884e-67]),
        (
            -1e200,
            -1e-200,
            [-4.641588833612779e66, -2.154434690031884e-67],
        ),
    ] {
        let result = Evaluator::new()
            .evaluate(&growth_model(
                ForecastSpec::fade_to_target(target, ForecastFadeShape::Geometric),
                Some(base),
                &[],
            ))
            .unwrap();
        // Signed high-precision cube-root levels with relative tolerance for exponentiation.
        for (index, expected) in [2, 3].into_iter().zip(middle) {
            let value = result.get("x", &quarter(index)).unwrap();
            assert!((value - expected).abs() < 1e-10 * expected.abs());
        }
        assert_eq!(
            result.get("x", &quarter(4)).unwrap().to_bits(),
            target.to_bits()
        );
    }
}

#[test]
fn geometric_fade_rejects_opposite_sign_and_zero_endpoints() {
    // A zero target, and a start level across zero, fail when the
    // specification is built.
    assert!(
        ForecastSpec::fade_to_target(0.0, ForecastFadeShape::Geometric)
            .validate()
            .is_err()
    );
    assert!(
        ForecastSpec::fade_to_target(50.0, ForecastFadeShape::Geometric)
            .with_param("start", json!(-10.0))
            .unwrap()
            .validate()
            .is_err()
    );
    // A base across zero from the target fails when the forecast runs.
    for base in [-100.0, 0.0] {
        let model = growth_model(
            ForecastSpec::fade_to_target(50.0, ForecastFadeShape::Geometric),
            Some(base),
            &[],
        );
        let error = Evaluator::new().evaluate(&model).unwrap_err();
        assert!(error.to_string().contains("same sign"), "{error}");
    }
    // An exponential fade without a half-life fails statically.
    assert!(
        ForecastSpec::fade_to_target(50.0, ForecastFadeShape::Exponential)
            .validate()
            .is_err()
    );
}

#[test]
fn exponential_fade_halves_the_remaining_gap_each_half_life() {
    let fade = ForecastSpec::fade_to_target(100.0, ForecastFadeShape::Exponential)
        .with_param("half_life", json!(1.0))
        .unwrap();
    let result = Evaluator::new()
        .evaluate(&growth_model(fade, Some(-60.0), &[]))
        .unwrap();
    for (index, expected) in [(2, 20.0), (3, 60.0), (4, 80.0)] {
        assert!((result.get("x", &quarter(index)).unwrap() - expected).abs() < 1e-12);
    }
}

// --- C4: stochastic kernels and versioned streams (STATEMENTS-EVALUATION-007) ---

/// Mean and variance of node `x` in the last period across Monte Carlo paths.
fn terminal_moments(forecast: ForecastSpec, base: f64, paths: usize) -> (f64, f64) {
    let config = MonteCarloConfig::new(paths, 20_261_117, ["x"]).with_path_data(true);
    let results = Evaluator::new()
        .evaluate_monte_carlo(&growth_model(forecast, Some(base), &[]), &config, None)
        .unwrap();
    assert_eq!(results.n_paths, paths);
    assert_eq!(
        results.forecast_periods,
        [quarter(2), quarter(3), quarter(4)]
    );
    // Path data is ordered by path, then period: the last period of each
    // path is every third value.
    let terminal: Vec<f64> = metric_paths(&results, "x")
        .chunks(3)
        .map(|path| path[2])
        .collect();
    assert_eq!(terminal.len(), paths);
    let (mean, variance) = mean_var(&terminal).expect("summary");
    (
        mean.expect("sample mean"),
        variance.expect("sample variance"),
    )
}

/// Sample moments after three steps against closed forms derived
/// independently of the kernels.
#[test]
fn stochastic_kernels_match_closed_form_moments() {
    // Three steps. Respectively a normal sum, GBM with log variance
    // 0.12 and an AR(1) with coefficient 0.6. For 20k paths the mean
    // tolerances are four standard errors. Variance allows four Gaussian
    // standard errors, or 10% for the skewed GBM distribution.
    for (forecast, base, expected_mean, expected_var, mean_tol, var_tol) in [
        (
            ForecastSpec::normal(2., 4., 1),
            -50.,
            -44.,
            48.,
            0.19595917942265423,
            1.92,
        ),
        (
            ForecastSpec::log_normal(0.03, 0.2, 2),
            80.,
            87.53394269641683,
            976.9052445068346,
            0.884038571333552,
            97.69052445068346,
        ),
        (
            ForecastSpec::mean_reverting(5., 0.4, 1.5, 3),
            -10.,
            1.76,
            3.3516,
            0.051781077624939394,
            0.134064,
        ),
    ] {
        let (mean, var) = terminal_moments(forecast, base, 20_000);
        assert!((mean - expected_mean).abs() < mean_tol, "mean: {mean}");
        assert!((var - expected_var).abs() < var_tol, "variance: {var}");
    }
}

/// The independently computed stream key and normal levels survive wire serialization.
#[test]
fn a_single_run_records_the_stream_of_its_seeded_levels() {
    let seed = 9_007_199_254_740_993;
    let result = Evaluator::new()
        .evaluate(&growth_model(
            ForecastSpec::normal(1.5, 3.0, seed),
            Some(100.0),
            &[],
        ))
        .unwrap();
    let streams = &result.provenance.as_ref().unwrap().forecast_streams;
    assert_eq!(streams.len(), 1);
    let recorded = &streams[0];
    assert_eq!(
        (
            recorded.node_id.as_str(),
            recorded.seed,
            recorded.stream_version
        ),
        ("x", seed, 1)
    );
    assert_eq!(recorded.state, 15_348_490_494_900_467_265);
    assert_eq!(recorded.stream, 877_397_971_517_946_828);
    for (index, expected) in [
        (2, 100.95847060170209),
        (3, 106.01938840863093),
        (4, 108.81714856009714),
    ] {
        let actual = result.get("x", &quarter(index)).unwrap();
        assert!((actual - expected).abs() < 1e-12, "Q{index}: {actual}");
    }
    // The record survives the wire with its integers exact.
    let wire = serde_json::to_value(recorded).unwrap();
    assert_eq!(wire["seed"], json!("9007199254740993"));
    assert_eq!(
        serde_json::from_value::<finstack_quant_statements::evaluator::ForecastStream>(wire)
            .unwrap(),
        *recorded
    );
    // A model without a stochastic forecast records no stream.
    let deterministic = Evaluator::new()
        .evaluate(&growth_model(ForecastSpec::growth(0.1), Some(100.0), &[]))
        .unwrap();
    assert!(
        deterministic
            .provenance
            .unwrap()
            .forecast_streams
            .is_empty()
    );
}

/// Zero volatility is the deterministic transition, exactly.
#[test]
fn zero_volatility_is_the_deterministic_transition() {
    let normal = Evaluator::new()
        .evaluate(&growth_model(
            ForecastSpec::normal(-2.5, 0.0, 9),
            Some(-10.0),
            &[],
        ))
        .unwrap();
    for (index, expected) in [(2, -12.5), (3, -15.0), (4, -17.5)] {
        assert_eq!(normal.get("x", &quarter(index)), Some(expected));
    }
    let reverting = Evaluator::new()
        .evaluate(&growth_model(
            ForecastSpec::mean_reverting(0.0, 0.5, 0.0, 9),
            Some(-16.0),
            &[],
        ))
        .unwrap();
    for (index, expected) in [(2, -8.0), (3, -4.0), (4, -2.0)] {
        assert_eq!(reverting.get("x", &quarter(index)), Some(expected));
    }
}

#[test]
fn lognormal_zero_volatility_restores_levels_over_the_entire_suffix() {
    // Unit opening level and one eighth log drift per period. Values
    // tabulated with 120-digit decimal exponentials at 1/8, 1/4 and 3/8.
    let result = Evaluator::new()
        .evaluate(&growth_model(
            ForecastSpec::log_normal(0.125, 0.0, 9),
            Some(1.0),
            &[],
        ))
        .expect("deterministic lognormal path");
    for (index, expected) in [
        (2, 1.133_148_453_066_826_3),
        (3, 1.284_025_416_687_741_4),
        (4, 1.454_991_414_618_201_3),
    ] {
        let actual = result
            .get("x", &quarter(index))
            .expect("published forecast");
        assert!((actual - expected).abs() <= 2.23e-16, "Q{index}: {actual}");
    }
}

#[test]
fn bootstrap_modes_state_their_domains() {
    use finstack_quant_statements::types::ForecastBootstrapMode;
    let history = vec![100.0, 110.0, 99.0];
    // Growth needs strictly positive history, start level and anchor.
    assert!(
        ForecastSpec::bootstrap(vec![100.0, 0.0, 5.0], ForecastBootstrapMode::Growth, 1)
            .validate()
            .is_err()
    );
    assert!(
        ForecastSpec::bootstrap(vec![100.0], ForecastBootstrapMode::Diff, 1)
            .validate()
            .is_err()
    );
    let growth = ForecastSpec::bootstrap(history.clone(), ForecastBootstrapMode::Growth, 1);
    assert!(
        growth
            .clone()
            .with_param("start", json!(-1.0))
            .unwrap()
            .validate()
            .is_err()
    );
    let error = Evaluator::new()
        .evaluate(&growth_model(growth.clone(), Some(-5.0), &[]))
        .unwrap_err();
    assert!(error.to_string().contains("strictly positive"), "{error}");
    // Every growth step is one of the two observed growth rates.
    let result = Evaluator::new()
        .evaluate(&growth_model(growth, Some(200.0), &[]))
        .unwrap();
    // Seed 1 PCG stream for x selects historical increments 1, 1, 0.
    for (index, expected) in [(2, 180.), (3, 162.), (4, 178.2)] {
        assert!((result.get("x", &quarter(index)).unwrap() - expected).abs() < 1e-12);
    }
    // Difference mode supports signed levels: every step is +10 or -11.
    let diff = ForecastSpec::bootstrap(history, ForecastBootstrapMode::Diff, 1);
    let result = Evaluator::new()
        .evaluate(&growth_model(diff, Some(-3.0), &[]))
        .unwrap();
    for (index, expected) in [(2, -14.), (3, -25.), (4, -15.)] {
        assert_eq!(result.get("x", &quarter(index)), Some(expected));
    }
}

// --- C5: latent one-peer correlation (STATEMENTS-EVALUATION-008) ---

fn correlated_with(forecast: ForecastSpec, peer: &str, rho: f64) -> ForecastSpec {
    forecast
        .with_param("correlation_with", json!(peer))
        .unwrap()
        .with_param("correlation", json!(rho))
        .unwrap()
}

/// Scalar nodes at 100 in the one actual period, declared in the given order.
fn peer_model_builder(nodes: &[(&str, ForecastSpec)]) -> ModelBuilder {
    let mut builder = ModelBuilder::new("peers");
    builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
    for (node, forecast) in nodes {
        builder.value_scalar(*node, &[(quarter(1), 100.0)]);
        builder.forecast(*node, forecast.clone());
    }
    builder
}

fn peer_model(nodes: &[(&str, ForecastSpec)]) -> FinancialModelSpec {
    peer_model_builder(nodes).build().unwrap()
}

/// Q2 raw levels. A constant initial level leaves correlation and variance unchanged.
fn first_levels(model: &FinancialModelSpec, node: &str, paths: usize) -> Vec<f64> {
    let config = MonteCarloConfig::new(paths, 5, model.nodes.keys().map(ToString::to_string))
        .with_path_data(true);
    let results = Evaluator::new()
        .evaluate_monte_carlo(model, &config, None)
        .unwrap();
    assert_eq!(results.n_paths, paths);
    assert_eq!(
        results.forecast_periods,
        [quarter(2), quarter(3), quarter(4)]
    );
    metric_paths(&results, node)
        .chunks(3)
        .map(|path| path[0])
        .collect()
}

/// A three-node chain gives the same paths whatever order its nodes are
/// declared in, and each link has the configured correlation; the ends of
/// the chain have the product of the two coefficients.
#[test]
fn a_three_node_chain_is_ordered_by_its_peers_not_its_declaration() {
    let unit = |seed| ForecastSpec::normal(0.0, 1.0, seed);
    let head = ("head", unit(1));
    let middle = ("middle", correlated_with(unit(2), "head", 0.8));
    let tail = ("tail", correlated_with(unit(3), "middle", -0.5));
    let forward = peer_model(&[head.clone(), middle.clone(), tail.clone()]);
    let reversed = peer_model(&[tail, middle, head]);

    let paths = 20_000;
    let shocks = |model: &FinancialModelSpec, node: &str| first_levels(model, node, paths);
    for node in ["head", "middle", "tail"] {
        assert_eq!(shocks(&forward, node), shocks(&reversed, node), "{node}");
    }
    let (head, middle, tail) = (
        shocks(&forward, "head"),
        shocks(&forward, "middle"),
        shocks(&forward, "tail"),
    );
    // The standard error of a sample correlation is about (1 - r^2) / sqrt(n),
    // at most 0.0071 here; four standard errors is under 0.03.
    for (levels, expected) in [
        (&head, 100.03132962775287),
        (&middle, 99.19150318542144),
        (&tail, 100.01179433549737),
    ] {
        assert!((levels[0] - expected).abs() < 1e-12);
    }
    for (left, right, expected) in [
        (&head, &middle, 0.8),
        (&middle, &tail, -0.5),
        (&head, &tail, -0.4),
    ] {
        let r = correlation(left, right).unwrap().expect("paired levels");
        assert!((r - expected).abs() < 0.03);
    }
    // Four standard errors for 20,000 unit normals.
    for levels in [&middle, &tail] {
        let variance = variance(levels).unwrap().expect("level variance");
        assert!((variance - 1.0).abs() < 0.04, "{variance}");
    }
}

/// Endpoint correlations use the same or opposite standard normal.
#[test]
fn unit_correlation_copies_or_negates_the_peer_shock_exactly() {
    // Independent path-by-path Q2 controls for seed 5 with peer seed 1.
    // Both series start at 100. The two columns are the +1 and -1 levels.
    let levels = [
        (100.52011494919903, 99.47988505080097),
        (98.88090649458992, 101.11909350541008),
        (99.91651438480393, 100.08348561519607),
        (99.82210795378069, 100.17789204621931),
        (97.92709240822009, 102.07290759177991),
        (98.49169450489798, 101.50830549510202),
        (99.94334807526629, 100.05665192473371),
        (99.94550970639412, 100.05449029360588),
        (98.69381395196541, 101.30618604803459),
        (100.47585157590967, 99.52414842409033),
        (99.55286848360007, 100.44713151639993),
        (99.35775069586677, 100.64224930413323),
        (99.95126565230912, 100.04873434769088),
        (99.36403517031904, 100.63596482968096),
        (100.4471018548118, 99.5528981451882),
        (98.92689728257332, 101.07310271742668),
        (101.88059298197216, 98.11940701802784),
        (100.74652355586169, 99.25347644413831),
        (99.16248125181662, 100.83751874818338),
        (100.42177276038294, 99.57822723961706),
        (99.64895940356801, 100.35104059643199),
        (99.99336619359912, 100.00663380640088),
        (100.32470597287113, 99.67529402712887),
        (100.99540059541894, 99.00459940458106),
        (98.67920636597238, 101.32079363402762),
        (101.45997451794919, 98.54002548205081),
        (99.74724613176684, 100.25275386823316),
        (99.77487558520988, 100.22512441479012),
        (99.82616928134524, 100.17383071865476),
        (99.80400387136442, 100.19599612863558),
        (100.2657153106027, 99.7342846893973),
        (99.9075197977914, 100.0924802022086),
        (100.36800007863702, 99.63199992136298),
        (99.39280213631864, 100.60719786368136),
        (100.46209868123087, 99.53790131876913),
        (99.27100934004811, 100.72899065995189),
        (99.34803856882208, 100.65196143117792),
        (100.34130251995802, 99.65869748004198),
        (99.08043736323084, 100.91956263676916),
        (99.92147973169621, 100.07852026830379),
        (98.59293896462965, 101.40706103537035),
        (99.03272553787687, 100.96727446212313),
        (99.20394039143311, 100.79605960856689),
        (99.47551814116667, 100.52448185883333),
        (99.82702449620679, 100.17297550379321),
        (98.43162415301947, 101.56837584698053),
        (99.35858903251577, 100.64141096748423),
        (97.86530292071508, 102.13469707928492),
        (100.02188356609622, 99.97811643390378),
        (99.90495712604034, 100.09504287395966),
        (98.94329361205727, 101.05670638794273),
        (101.1905774720395, 98.8094225279605),
        (100.79276095432658, 99.20723904567342),
        (100.51379686015136, 99.48620313984864),
        (100.24638357487116, 99.75361642512884),
        (101.16218454834693, 98.83781545165307),
        (100.50664688790893, 99.49335311209107),
        (100.82614259058946, 99.17385740941054),
        (100.98332612233342, 99.01667387766658),
        (99.95685578301467, 100.04314421698533),
        (99.32716814233316, 100.67283185766684),
        (99.51189966276445, 100.48810033723555),
        (100.37906513096841, 99.62093486903159),
        (99.29528025017362, 100.70471974982638),
    ];
    for rho in [1.0, -1.0] {
        let model = peer_model(&[
            (
                "follower",
                correlated_with(ForecastSpec::normal(0.0, 1.0, 2), "peer", rho),
            ),
            ("peer", ForecastSpec::normal(0.0, 1.0, 1)),
        ]);
        let peer = first_levels(&model, "peer", 64);
        let follower = first_levels(&model, "follower", 64);
        for ((peer, follower), (positive, negative)) in peer.iter().zip(&follower).zip(levels) {
            assert!((peer - positive).abs() < 1e-12);
            if rho == 1.0 {
                assert_eq!(follower, peer);
            } else {
                assert!((follower - negative).abs() < 1e-12);
            }
        }
        assert!((correlation(&peer, &follower).unwrap().unwrap() - rho).abs() < 1e-14);
    }
}

#[test]
fn peer_cycles_and_volatility_free_peers_are_rejected_at_build() {
    let unit = |seed| ForecastSpec::normal(0.0, 1.0, seed);
    // A two-node and a three-node cycle.
    let two = peer_model_builder(&[
        ("a", correlated_with(unit(1), "b", 0.5)),
        ("b", correlated_with(unit(2), "a", 0.5)),
    ])
    .build()
    .unwrap_err();
    assert!(two.to_string().contains("cycle"), "{two}");
    let three = peer_model_builder(&[
        ("a", correlated_with(unit(1), "b", 0.5)),
        ("b", correlated_with(unit(2), "c", 0.5)),
        ("c", correlated_with(unit(3), "a", 0.5)),
    ])
    .build()
    .unwrap_err();
    assert!(three.to_string().contains("cycle"), "{three}");
    // A zero coefficient is not a dependency, so it closes no cycle.
    peer_model(&[
        ("a", correlated_with(unit(1), "b", 0.5)),
        ("b", correlated_with(unit(2), "a", 0.0)),
    ]);
    // An active correlation needs positive volatility on both nodes.
    let flat = ForecastSpec::normal(0.0, 0.0, 9);
    for nodes in [
        [
            ("a", correlated_with(unit(1), "b", 0.5)),
            ("b", flat.clone()),
        ],
        [("a", correlated_with(flat, "b", 0.5)), ("b", unit(2))],
    ] {
        let error = peer_model_builder(&nodes).build().unwrap_err();
        assert!(error.to_string().contains("std_dev"), "{error}");
    }
    // The peer is a known, distinct stochastic node.
    for peer in ["a", "missing"] {
        assert!(
            peer_model_builder(&[("a", correlated_with(unit(1), peer, 0.5))])
                .build()
                .is_err()
        );
    }
}

/// A non-zero correlation needs Monte Carlo; a zero one is an ordinary node.
#[test]
fn active_correlation_is_rejected_in_a_single_run() {
    let unit = |seed| ForecastSpec::normal(0.0, 1.0, seed);
    let model = |rho| peer_model(&[("a", correlated_with(unit(1), "b", rho)), ("b", unit(2))]);
    let error = Evaluator::new().evaluate(&model(0.5)).unwrap_err();
    assert!(error.to_string().contains("Monte Carlo"), "{error}");
    let uncorrelated = Evaluator::new()
        .evaluate(&peer_model(&[("a", unit(1)), ("b", unit(2))]))
        .unwrap();
    let zero = Evaluator::new().evaluate(&model(0.0)).unwrap();
    for (q, expected) in [
        (2, 99.84968084555369),
        (3, 99.88485203788618),
        (4, 98.34756562674784),
    ] {
        let value = zero.get("a", &quarter(q)).unwrap();
        assert_eq!(uncorrelated.get("a", &quarter(q)), Some(value));
        assert!((value - expected).abs() < 1e-12);
    }
}

/// The peer's shocks are generated even when it publishes explicit values
/// through the whole suffix, so the follower's paths do not change.
#[test]
fn peer_shocks_follow_the_peer_forecast_not_its_published_cells() {
    let unit = |seed| ForecastSpec::normal(0.0, 1.0, seed);
    let follower = ("follower", correlated_with(unit(2), "peer", 0.7));
    let config = MonteCarloConfig::new(8, 5, ["follower", "peer"]).with_path_data(true);

    // The peer publishes explicit values in every forecast period.
    let mut published = peer_model_builder(std::slice::from_ref(&follower));
    published.value_scalar(
        "peer",
        &[
            (quarter(1), 100.0),
            (quarter(2), 1.0),
            (quarter(3), 2.0),
            (quarter(4), 3.0),
        ],
    );
    published.forecast("peer", unit(1));
    let published = published.build().unwrap();
    let plain = peer_model(&[follower.clone(), ("peer", unit(1))]);
    let run = |model: &FinancialModelSpec| {
        let results = Evaluator::new()
            .evaluate_monte_carlo(model, &config, None)
            .unwrap();
        assert_eq!(results.n_paths, 8);
        assert_eq!(
            results.forecast_periods,
            [quarter(2), quarter(3), quarter(4)]
        );
        let levels = metric_paths(&results, "follower");
        assert!((levels[0] - 99.35497562948272).abs() < 1e-12);
        levels
    };
    assert_eq!(run(&published), run(&plain));
}

// --- C6: trend extrapolation (STATEMENTS-EVALUATION-009) ---

fn trend_values(forecast: ForecastSpec) -> [f64; 3] {
    let result = Evaluator::new()
        .evaluate(&growth_model(forecast, Some(100.0), &[]))
        .unwrap();
    [2, 3, 4].map(|index| result.get("x", &quarter(index)).unwrap())
}

/// Damped Holt against a recursion worked by hand for [10, 12, 15] with
/// alpha = beta = 0.5 and phi = 0.9: the initial trend is (15 - 10) / 2 =
/// 2.5; the updates give L = 12.125, B = 2.1875 and then L = 14.546875,
/// B = 2.1953125; the forecasts add B times 0.9, 1.71 and 2.439.
#[test]
fn damped_holt_matches_a_hand_recursion() {
    let holt = ForecastSpec::time_series(vec![10.0, 12.0, 15.0], ForecastTrendMethod::Exponential)
        .with_param("alpha", json!(0.5))
        .unwrap()
        .with_param("beta", json!(0.5))
        .unwrap()
        .with_param("phi", json!(0.9))
        .unwrap();
    // Independently smoothed level 14.546875 and damped trend 2.1953125.
    let expected = [16.52265625, 18.300859375, 19.9012421875];
    for (value, expected) in trend_values(holt).iter().zip(expected) {
        assert!((value - expected).abs() < 1e-12, "{value} vs {expected}");
    }
}

/// The moving-average rule: with the window equal to the history the
/// forecast is the constant mean; with one more observation the trend is
/// the difference of the two trailing means, centred by (W - 1) / 2.
#[test]
fn moving_average_is_constant_when_the_window_is_the_history() {
    let moving = |history: Vec<f64>| {
        ForecastSpec::time_series(history, ForecastTrendMethod::MovingAverage)
            .with_param("window", json!(3))
            .unwrap()
    };
    assert_eq!(trend_values(moving(vec![10.0, 20.0, 60.0])), [30.0; 3]);
    // Means 30 and 20, trend 10: 30 + 10 (1 + h) continues the line.
    assert_eq!(
        trend_values(moving(vec![10.0, 20.0, 30.0, 40.0])),
        [50.0, 60.0, 70.0]
    );
}

/// The linear trend keeps a small slope at a large level.
#[test]
fn linear_trend_keeps_a_small_slope_at_a_large_level() {
    let history = vec![
        1_000_000_000_000_003.,
        1_000_000_000_000_006.,
        1_000_000_000_000_009.,
        1_000_000_000_000_012.,
        1_000_000_000_000_015.,
        1_000_000_000_000_018.,
    ];
    let values = trend_values(ForecastSpec::time_series(
        history,
        ForecastTrendMethod::Linear,
    ));
    for (value, expected) in values.iter().zip([
        1_000_000_000_000_021.,
        1_000_000_000_000_024.,
        1_000_000_000_000_027.,
    ]) {
        assert!((value - expected).abs() <= 0.5, "{value} vs {expected}");
    }
}

/// Trend parameters are checked when the specification is validated, with
/// no forecast period needed.
#[test]
fn trend_parameters_are_checked_statically() {
    let exponential = |alpha: f64, beta: f64| {
        ForecastSpec::time_series(vec![1.0, 2.0, 3.0], ForecastTrendMethod::Exponential)
            .with_param("alpha", json!(alpha))
            .unwrap()
            .with_param("beta", json!(beta))
            .unwrap()
    };
    assert!(exponential(0.5, 0.5).validate().is_ok());
    for (alpha, beta) in [(1.0, 0.5), (0.5, 1.0), (0.0, 0.5), (0.5, 0.0)] {
        assert!(
            exponential(alpha, beta).validate().is_err(),
            "{alpha}, {beta}"
        );
    }
    // The damping factor may be exactly one, and not above it.
    for (phi, valid) in [(1.0, true), (0.5, true), (1.5, false), (0.0, false)] {
        let spec = exponential(0.5, 0.5).with_param("phi", json!(phi)).unwrap();
        assert_eq!(spec.validate().is_ok(), valid, "{phi}");
    }
    // The exponential method needs both smoothing factors.
    assert!(
        ForecastSpec::time_series(vec![1.0, 2.0, 3.0], ForecastTrendMethod::Exponential)
            .validate()
            .is_err()
    );
    // At least two observations, and a window no longer than the history.
    assert!(
        ForecastSpec::time_series(vec![1.0], ForecastTrendMethod::Linear)
            .validate()
            .is_err()
    );
    let window = |window: u64| {
        ForecastSpec::time_series(vec![1.0, 2.0, 3.0], ForecastTrendMethod::MovingAverage)
            .with_param("window", json!(window))
            .unwrap()
    };
    assert!(window(3).validate().is_ok());
    assert!(window(4).validate().is_err());
}

// --- C7: seasonal decomposition (STATEMENTS-EVALUATION-010) ---

/// Through the evaluator: two exact cycles of `2 t + s` forecast the final
/// trend plus each phase's effect, and a multiplicative series with a zero
/// observation forecasts its pattern at the trend level.
#[test]
fn seasonal_forecasts_continue_trend_and_phase_from_the_history() {
    let history = vec![5., 3., 2., 10., 13., 11., 10., 18.];
    let additive = trend_values(ForecastSpec::seasonal(history, 4, SeasonalMode::Additive));
    for (value, expected) in additive.iter().zip([19., 15., 12.]) {
        assert!((value - expected).abs() < 1e-12, "{value}");
    }
    let multiplicative = trend_values(ForecastSpec::seasonal(
        vec![0.0, 20.0, 30.0, 50.0, 0.0, 20.0, 30.0, 50.0],
        4,
        SeasonalMode::Multiplicative,
    ));
    for (value, expected) in multiplicative.iter().zip([0.0, 20.0, 30.0]) {
        assert!((value - expected).abs() < 1e-12, "{value}");
    }
    // Static requirements: two complete seasons, and growth above -1 in
    // multiplicative mode.
    assert!(
        ForecastSpec::seasonal(vec![1.0; 7], 4, SeasonalMode::Additive)
            .validate()
            .is_err()
    );
    assert!(
        ForecastSpec::seasonal(vec![1.0; 8], 4, SeasonalMode::Multiplicative)
            .with_param("growth", json!(-1.0))
            .unwrap()
            .validate()
            .is_err()
    );
}
