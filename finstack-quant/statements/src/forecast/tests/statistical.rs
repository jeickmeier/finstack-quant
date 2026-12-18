use super::*;
use finstack_quant_core::dates::PeriodId;

// Reference paths prepared offline with Python integer PCG XSL-RR 128/64,
// stream v1 SHA-256 keys, 53-bit uniforms, Box-Muller pairs and explicit
// drift/volatility parameters. Libm rounding is allowed at 1e-13 relative
// or 1e-13 absolute for levels smaller than one.
fn check(values: &IndexMap<PeriodId, f64>, periods: &[PeriodId], expected: &[f64]) {
    assert_eq!(values.len(), expected.len());
    assert_eq!(periods.len(), expected.len());
    for (period, &target) in periods.iter().zip(expected) {
        assert!(
            (values[period] - target).abs() <= 1e-13 * target.abs().max(1.0),
            "{period} expected {target}, got {}",
            values[period]
        );
    }
}
const PATH5_Z: [f64; 2] = [-0.7957210497517349, 0.770432025629443];
const NODE_Z: [f64; 4] = [
    -0.2532492364617779,
    0.8684450793485553,
    0.4136573266935042,
    -1.3332318424727556,
];
/// The stream of node `node` for `seed`, on path `path` of run 0 when set.
fn rng_for(seed: u64, path: Option<u64>) -> Pcg64Rng {
    StreamKey {
        seed,
        node_id: "node",
        path: path.map(|path| PathId { run_seed: 0, path }),
    }
    .rng()
    .expect("stream")
}

fn normal_forecast(
    base_value: f64,
    periods: &[PeriodId],
    params: &DistributionParams,
) -> Result<IndexMap<PeriodId, f64>> {
    normal_forecast_with_stream(base_value, periods, params, &mut rng_for(params.seed, None))
        .map(|(values, _)| values)
}

fn lognormal_forecast(
    base_value: f64,
    periods: &[PeriodId],
    params: &DistributionParams,
) -> Result<IndexMap<PeriodId, f64>> {
    lognormal_forecast_with_stream(base_value, periods, params, &mut rng_for(params.seed, None))
        .map(|(values, _)| values)
}

fn mean_reverting_forecast(
    base_value: f64,
    periods: &[PeriodId],
    params: &MeanRevertingParams,
) -> Result<IndexMap<PeriodId, f64>> {
    mean_reverting_forecast_with_stream(
        base_value,
        periods,
        params,
        &mut rng_for(params.seed, None),
    )
    .map(|(values, _)| values)
}

fn bootstrap_forecast(
    base_value: f64,
    periods: &[PeriodId],
    params: &BootstrapParams,
) -> Result<IndexMap<PeriodId, f64>> {
    bootstrap_forecast_with_stream(base_value, periods, params, &mut rng_for(params.seed, None))
}

fn distribution(mean: f64, std_dev: f64, seed: u64) -> DistributionParams {
    DistributionParams {
        start: None,
        mean,
        std_dev,
        seed,
        correlation_with: None,
        correlation: None,
        min: None,
        max: None,
    }
}

fn lognormal_params() -> DistributionParams {
    distribution(0.02, 0.1, 7)
}

fn correlated(
    parameters: &ForecastSpec,
    base_value: f64,
    periods: &[PeriodId],
    node_id: &str,
    peer_id: &str,
    cache: &IndexMap<NodeId, IndexMap<PeriodId, f64>>,
) -> Result<(IndexMap<PeriodId, f64>, IndexMap<PeriodId, f64>)> {
    monte_carlo_correlated_series(CorrelatedMonteCarloSeries {
        parameters,
        base_value,
        forecast_periods: periods,
        path: PathId {
            run_seed: 0,
            path: 1,
        },
        node_id,
        peer_id,
        rho: 0.5,
        mc_z_cache: cache,
    })
}

fn peer_cache(periods: &[PeriodId], z: f64) -> IndexMap<NodeId, IndexMap<PeriodId, f64>> {
    let mut cache: IndexMap<NodeId, IndexMap<PeriodId, f64>> = IndexMap::new();
    let entry = cache.entry(NodeId::new("peer")).or_default();
    for period in periods {
        entry.insert(*period, z);
    }
    cache
}

#[test]
fn lognormal_zero_base_is_rejected() {
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
    ];
    let error = lognormal_forecast_with_stream(
        0.0,
        &periods,
        &lognormal_params(),
        &mut rng_for(7, Some(11)),
    )
    .expect_err("zero cannot anchor a GBM path");
    assert!(error.to_string().contains("strictly positive"));
}

/// A misspelled parameter must fail loudly rather than be ignored: a
/// rename left half-done, `sigma: 0.4` beside a stale `std_dev: 0.1`,
/// would otherwise simulate at a quarter of the intended volatility.
#[test]
fn statistical_forecast_rejects_unknown_parameter_keys() {
    let spec = crate::types::ForecastSpec::log_normal(0.02, 0.1, 7);
    let msg = spec
        .with_param("sigma", serde_json::json!(0.4))
        .expect_err("an unknown parameter must be rejected")
        .to_string();
    assert!(
        msg.contains("sigma") && msg.contains("std_dev"),
        "error should name the bad key and list the allowed set: {msg}"
    );
}

/// Correlation keys stay legal on statistical methods.
#[test]
fn correlation_keys_are_allowed_on_statistical_methods() {
    let mut spec = crate::types::ForecastSpec::log_normal(0.02, 0.1, 7);
    spec = spec
        .clone()
        .with_param("correlation_with", serde_json::json!("peer"))
        .unwrap();
    spec = spec
        .clone()
        .with_param("correlation", serde_json::json!(0.5))
        .unwrap();
    let parameters = spec;
    assert_eq!(correlation(&parameters), Some(("peer", 0.5)));
}

#[test]
fn correlation_requires_both_keys_and_a_valid_rho() {
    let mut half = lognormal_params();
    half.correlation = Some(0.5);
    assert!(ForecastSpec::Normal(half).validate().is_err());

    let mut out_of_range = lognormal_params();
    out_of_range.correlation_with = Some("peer".into());
    out_of_range.correlation = Some(1.5);
    assert!(ForecastSpec::Normal(out_of_range).validate().is_err());
}

/// A non-finite base must fail the same strict-positive validation as zero
/// and negative anchors. Non-finite formula outputs can reach
/// `determine_base_value`, so the forecast boundary must fail closed.
#[test]
fn lognormal_rejects_non_finite_base_value() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    let err = lognormal_forecast(f64::NAN, &periods, &lognormal_params())
        .expect_err("NaN base must be rejected");
    assert!(
        err.to_string().contains("finite"),
        "error should flag the non-finite base: {err}"
    );
}

/// Correlated and independent paths apply the same strictly-positive base
/// requirement, so enabling correlation cannot change validation.
#[test]
fn correlated_lognormal_rejects_negative_base_like_independent_path() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    let params = lognormal_params();

    let independent_err = lognormal_forecast(-5.0, &periods, &params)
        .expect_err("independent path must reject a negative base");

    let cache = peer_cache(&periods, 0.5);
    let correlated_err = correlated(
        &ForecastSpec::LogNormal(params),
        -5.0,
        &periods,
        "node",
        "peer",
        &cache,
    )
    .expect_err("correlated path must reject a negative base like the independent path");

    for err in [&independent_err, &correlated_err] {
        assert!(
            err.to_string().contains("negative") || err.to_string().contains("non-negative"),
            "both paths should reject a negative base for the same reason: {err}"
        );
    }
}

/// The correlated path must also reject a non-finite base.
#[test]
fn correlated_lognormal_rejects_non_finite_base() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    let cache = peer_cache(&periods, 0.5);
    let err = correlated(
        &ForecastSpec::LogNormal(lognormal_params()),
        f64::NAN,
        &periods,
        "node",
        "peer",
        &cache,
    )
    .expect_err("correlated path must reject a non-finite base");
    assert!(
        err.to_string().contains("finite"),
        "error should flag the non-finite base: {err}"
    );
}

#[test]
fn direct_lognormal_shocks_reject_negative_base() {
    let periods = vec![PeriodId::quarter(2025, 1).unwrap()];
    assert!(
        lognormal_forecast_with_stream(-5.0, &periods, &lognormal_params(), &mut rng_for(7, None))
            .is_err()
    );
}

fn mean_reverting_params() -> MeanRevertingParams {
    MeanRevertingParams {
        start: None,
        long_run_mean: 0.05,
        reversion_speed: 0.25,
        std_dev: 0.01,
        seed: 42,
        correlation_with: None,
        correlation: None,
        min: None,
        max: None,
    }
}

#[test]
fn mean_reverting_is_deterministic_per_seed() {
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
    ];
    let params = mean_reverting_params();
    let a = mean_reverting_forecast(0.10, &periods, &params).expect("forecast");
    let b = mean_reverting_forecast(0.10, &periods, &params).expect("forecast");
    assert_eq!(a, b);

    let other_seed = MeanRevertingParams { seed: 43, ..params };
    let c = mean_reverting_forecast(0.10, &periods, &other_seed).expect("forecast");
    check(&a, &periods, &[0.08496750763538223, 0.08491008152002222]);
    check(&c, &periods, &[0.09321769092651738, 0.07826718718603079]);
    assert_ne!(a[&periods[0]], c[&periods[0]]);
}

/// With `std_dev = 0` the AR(1) recurrence is deterministic geometric
/// decay of the gap: `gap_t = (1 - κ)^t · gap_0`.
#[test]
fn mean_reverting_zero_vol_decays_gap_geometrically() {
    let periods: Vec<PeriodId> = (1..=4)
        .map(|q| PeriodId::quarter(2025, q).expect("valid period fixture"))
        .collect();
    let params = MeanRevertingParams {
        std_dev: 0.0,
        ..mean_reverting_params()
    };

    let results = mean_reverting_forecast(0.10, &periods, &params).expect("forecast");
    check(
        &results,
        &periods,
        &[0.0875, 0.078125, 0.07109375, 0.0658203125],
    );
}

#[test]
fn mean_reverting_rejects_out_of_range_reversion_speed() {
    for speed in [0.0, -0.5, 1.5, f64::NAN] {
        let params = MeanRevertingParams {
            reversion_speed: speed,
            ..mean_reverting_params()
        };
        let err = ForecastSpec::MeanReverting(params)
            .validate()
            .expect_err("out-of-range reversion_speed");
        assert!(err.to_string().contains("reversion_speed"), "{err}");
    }
}

#[test]
fn mean_reverting_rejects_missing_parameters_and_bad_base() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    for missing in ["long_run_mean", "reversion_speed", "std_dev", "seed"] {
        let spec = crate::types::ForecastSpec::mean_reverting(0.05, 0.25, 0.01, 42);
        let mut params = spec.params();
        params.shift_remove(missing);
        assert!(
            crate::types::ForecastSpec::from_params(spec.method(), params).is_err(),
            "missing '{missing}' must be rejected"
        );
    }
    assert!(mean_reverting_forecast(f64::NAN, &periods, &mean_reverting_params()).is_err());
}

/// The returned shocks are exactly the generator draws, without inversion.
#[test]
fn mean_reverting_records_the_sampled_shocks() {
    let periods = vec![
        PeriodId::quarter(2025, 1).unwrap(),
        PeriodId::quarter(2025, 2).unwrap(),
    ];
    let (values, shocks) = mean_reverting_forecast_with_stream(
        0.10,
        &periods,
        &mean_reverting_params(),
        &mut rng_for(42, Some(5)),
    )
    .expect("forecast");
    check(
        &values,
        &periods,
        &[0.07954278950248266, 0.07986141238315642],
    );
    check(&shocks, &periods, &PATH5_Z);
}

/// With ρ = ±1 the correlated series' shocks must equal (mirror) the
/// peer's Z-scores exactly, applied through the AR(1) recurrence.
#[test]
fn mean_reverting_correlated_series_mixes_peer_shocks() {
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
    ];
    let peer_z = [0.7, -1.2];
    let mut cache: IndexMap<NodeId, IndexMap<PeriodId, f64>> = IndexMap::new();
    let entry = cache.entry(NodeId::new("peer")).or_default();
    for (pid, z) in periods.iter().zip(peer_z) {
        entry.insert(*pid, z);
    }

    for (rho, z, levels) in [
        (1.0, [0.7, -1.2], [0.0945, 0.071375]),
        (-1.0, [-0.7, 1.2], [0.0805, 0.084875]),
    ] {
        let parameters = ForecastSpec::MeanReverting(MeanRevertingParams {
            correlation_with: Some("peer".into()),
            correlation: Some(rho),
            ..mean_reverting_params()
        });

        let (values, z_out) = monte_carlo_correlated_series(CorrelatedMonteCarloSeries {
            parameters: &parameters,
            base_value: 0.10,
            forecast_periods: &periods,
            path: PathId {
                run_seed: 0,
                path: 1,
            },
            node_id: "node",
            peer_id: "peer",
            rho,
            mc_z_cache: &cache,
        })
        .expect("correlated series");

        check(&z_out, &periods, &z);
        check(&values, &periods, &levels);
    }
}

fn bootstrap_params() -> BootstrapParams {
    BootstrapParams {
        start: None,
        historical: vec![100.0, 105.0, 99.75, 109.725],
        mode: ForecastBootstrapMode::Growth,
        seed: 42,
        min: None,
        max: None,
    }
}

#[test]
fn bootstrap_is_deterministic_per_seed() {
    let periods: Vec<_> = (0..8)
        .map(|q| PeriodId::quarter(2025 + q / 4, (q % 4 + 1) as u8).expect("valid quarter"))
        .collect();
    let params = bootstrap_params();
    let a = bootstrap_forecast(100.0, &periods, &params).expect("forecast");
    let b = bootstrap_forecast(100.0, &periods, &params).expect("forecast");
    assert_eq!(a, b);

    let other_seed = BootstrapParams { seed: 43, ..params };
    let c = bootstrap_forecast(100.0, &periods, &other_seed).expect("forecast");
    // PCG64 indices for seeds 42 and 43 are 21100100 and 21021111.
    check(
        &a,
        &periods,
        &[
            110.,
            104.5,
            99.275,
            104.23875,
            109.4506875,
            103.978153125,
            109.17706078125,
            114.6359138203125,
        ],
    );
    check(
        &c,
        &periods,
        &[
            110.,
            104.5,
            109.725,
            120.6975,
            114.662625,
            108.92949375,
            103.4830190625,
            98.308868109375,
        ],
    );
    assert_ne!(a, c);
}

/// Growth mode resamples the observed rates {+5%, -5%, +10%}; every step
/// must compound one of exactly those rates and stay positive.
#[test]
fn bootstrap_growth_mode_resamples_observed_rates() {
    let periods: Vec<PeriodId> = (1..=4)
        .map(|q| PeriodId::quarter(2025, q).expect("valid period fixture"))
        .collect();
    let results = bootstrap_forecast(100.0, &periods, &bootstrap_params()).expect("forecast");

    check(&results, &periods, &[110., 104.5, 99.275, 104.23875]);
}

/// Diff mode resamples level changes and works for sign-crossing series
/// that growth mode must reject.
#[test]
fn bootstrap_diff_mode_handles_sign_crossing_history() {
    let periods: Vec<PeriodId> = (1..=4)
        .map(|q| PeriodId::quarter(2025, q).expect("valid period fixture"))
        .collect();
    let params = BootstrapParams {
        start: None,
        historical: vec![-10.0, 5.0, -2.0, 8.0],
        mode: ForecastBootstrapMode::Diff,
        seed: 7,
        min: None,
        max: None,
    };

    let results = bootstrap_forecast(0.0, &periods, &params).expect("forecast");
    // Seed 7, PCG64 indices 1012.
    check(&results, &periods, &[-7., 8., 1., 11.]);
}

#[test]
fn bootstrap_growth_mode_rejects_non_positive_history() {
    let params = BootstrapParams {
        historical: vec![100.0, 0.0, 50.0],
        ..bootstrap_params()
    };
    let err = ForecastSpec::Bootstrap(params)
        .validate()
        .expect_err("non-positive history in growth mode");
    assert!(err.to_string().contains("strictly positive"), "{err}");
}

#[test]
fn bootstrap_rejects_short_history_bad_mode_and_missing_seed() {
    let params = BootstrapParams {
        historical: vec![100.0],
        ..bootstrap_params()
    };
    assert!(ForecastSpec::Bootstrap(params).validate().is_err());

    let spec = crate::types::ForecastSpec::bootstrap(
        vec![100.0, 105.0],
        ForecastBootstrapMode::Growth,
        42,
    );
    let err = spec
        .with_param("mode", serde_json::json!("block"))
        .expect_err("bad mode");
    assert!(err.to_string().contains("mode"), "{err}");

    let spec = crate::types::ForecastSpec::bootstrap(
        vec![100.0, 105.0],
        ForecastBootstrapMode::Growth,
        42,
    );
    let mut params = spec.params();
    params.shift_remove("seed");
    assert!(crate::types::ForecastSpec::from_params(spec.method(), params).is_err());
}

#[test]
fn test_normal_forecast_deterministic() {
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
    ];
    let params = distribution(100_000.0, 15_000.0, 42);

    let (results1, shocks) =
        normal_forecast_with_stream(0.0, &periods, &params, &mut rng_for(42, None))
            .expect("normal");
    check(
        &results1,
        &periods,
        &[96201.26145307333, 209227.93764330167],
    );
    check(&shocks, &periods, &NODE_Z[..2]);
    let results2 = normal_forecast(0.0, &periods, &params).expect("normal_forecast should succeed");

    assert_eq!(results1, results2);
}

#[test]
fn test_normal_forecast_different_seeds() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];

    let results1 = normal_forecast(0.0, &periods, &distribution(100_000.0, 15_000.0, 42))
        .expect("normal_forecast should succeed");
    let results2 = normal_forecast(0.0, &periods, &distribution(100_000.0, 15_000.0, 43))
        .expect("normal_forecast should succeed");

    check(&results1, &periods, &[96201.26145307333]);
    check(&results2, &periods, &[108576.53638977607]);
    assert_ne!(results1[&periods[0]], results2[&periods[0]]);
}

#[test]
fn test_normal_forecast_rejects_invalid_parameters() {
    for invalid in [distribution(0.0, -1.0, 42), distribution(f64::NAN, 1.0, 42)] {
        assert!(ForecastSpec::Normal(invalid).validate().is_err());
    }

    for missing in ["mean", "std_dev", "seed"] {
        let spec = crate::types::ForecastSpec::normal(100_000.0, 15_000.0, 42);
        let mut params = spec.params();
        params.shift_remove(missing);
        assert!(
            crate::types::ForecastSpec::from_params(spec.method(), params).is_err(),
            "missing '{missing}' must be rejected"
        );
    }
}

#[test]
fn test_lognormal_forecast_always_positive() {
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
        PeriodId::quarter(2025, 3).expect("valid period fixture"),
        PeriodId::quarter(2025, 4).expect("valid period fixture"),
    ];

    let (results, shocks) = lognormal_forecast_with_stream(
        1.0,
        &periods,
        &distribution(11.5, 0.15, 42),
        &mut rng_for(42, None),
    )
    .expect("lognormal");
    check(&shocks, &periods, &NODE_Z);
    check(
        &results,
        &periods,
        &[
            93972.98389121963,
            10449075854.107815,
            1085240455625042.2,
            8.673101305368165e19,
        ],
    );
    for value in results.values() {
        assert!(*value > 0.0);
    }
}

#[test]
fn test_lognormal_forecast_deterministic() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    let params = distribution(11.5, 0.15, 42);

    let results1 =
        lognormal_forecast(1.0, &periods, &params).expect("lognormal_forecast should succeed");
    let results2 =
        lognormal_forecast(1.0, &periods, &params).expect("lognormal_forecast should succeed");

    check(&results1, &periods, &[93972.98389121963]);
    assert_eq!(results1, results2);
}

/// The exponent is not clipped: a level that cannot be represented is a
/// computation error in either direction, while a positive subnormal is
/// a valid level.
#[test]
fn lognormal_rejects_unrepresentable_levels_and_accepts_a_subnormal() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    for mean in [1000.0, -1000.0] {
        let error = lognormal_forecast(1.0, &periods, &distribution(mean, 0.0, 42))
            .expect_err("overflow and underflow to zero are errors");
        assert!(error.to_string().contains("strictly positive"), "{error}");
    }
    // exp(-740) is about 4.2e-322: below the smallest normal double
    // (2.2e-308) and above the smallest subnormal (4.9e-324).
    let values = lognormal_forecast(1.0, &periods, &distribution(-740.0, 0.0, 42))
        .expect("a positive subnormal is representable");
    let level = values[&periods[0]];
    assert!(level > 0.0 && level < f64::MIN_POSITIVE, "{level}");
    // A subnormal base is a valid strictly positive anchor.
    let from_subnormal =
        lognormal_forecast(5e-324, &periods, &distribution(1.0, 0.0, 42)).expect("subnormal base");
    assert!(from_subnormal[&periods[0]] > 0.0);
}

/// Normal forecast must never produce NaN or non-finite values — exercises
/// the Box-Muller guard against ln(0) across many seeds.
#[test]
fn test_normal_forecast_no_nan() {
    let periods: Vec<_> = (0..100)
        .map(|i| {
            PeriodId::quarter(2025 + i / 4, ((i % 4) as u8) + 1).expect("valid period fixture")
        })
        .collect();

    for seed in 0..1000 {
        let result = normal_forecast(0.0, &periods, &distribution(100.0, 15.0, seed))
            .expect("normal_forecast should succeed");
        assert_eq!(result.len(), periods.len());
        for value in result.values() {
            assert!(
                value.is_finite(),
                "Non-finite value produced with seed {}",
                seed
            );
        }
    }
}

/// Lognormal with std_dev=0.0 is a deterministic geometric path whose
/// per-period multiplier is `exp(mean)`.
#[test]
fn test_lognormal_zero_stddev_degenerate() {
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
        PeriodId::quarter(2025, 3).expect("valid period fixture"),
    ];

    let values = lognormal_forecast(1.0, &periods, &distribution(11.5, 0.0, 42))
        .expect("lognormal std_dev=0 should succeed");
    check(
        &values,
        &periods,
        &[98715.7710107605, 9744803446.248903, 961965785544776.4],
    );
}

#[test]
fn gaussian_kernels_retain_exact_draws_when_levels_round_flat() {
    let periods = [
        PeriodId::quarter(2025, 1).unwrap(),
        PeriodId::quarter(2025, 2).unwrap(),
    ];
    let flat = distribution(0.0, 1e-20, 42);
    let mean_reverting = MeanRevertingParams {
        long_run_mean: 1e16,
        reversion_speed: 0.1,
        std_dev: 1e-20,
        ..mean_reverting_params()
    };
    let runs = [
        (
            "Normal",
            normal_forecast_with_stream(1e16, &periods, &flat, &mut rng_for(42, Some(5))),
        ),
        (
            "LogNormal",
            lognormal_forecast_with_stream(1e16, &periods, &flat, &mut rng_for(42, Some(5))),
        ),
        (
            "MeanReverting",
            mean_reverting_forecast_with_stream(
                1e16,
                &periods,
                &mean_reverting,
                &mut rng_for(42, Some(5)),
            ),
        ),
    ];
    for (method, run) in runs {
        let (values, shocks) = run.expect("forecast");
        assert_eq!(values.len(), 2, "{method}");
        check(&values, &periods, &[1e16, 1e16]);
        check(&shocks, &periods, &PATH5_Z);
    }
}

#[test]
fn deterministic_correlated_node_cannot_anchor_a_later_node() {
    let periods = [
        PeriodId::quarter(2025, 1).unwrap(),
        PeriodId::quarter(2025, 2).unwrap(),
    ];
    let cache = peer_cache(&periods, 0.5);
    let flat = ForecastSpec::Normal(DistributionParams {
        std_dev: 0.0,
        ..lognormal_params()
    });
    let (_, shocks) = monte_carlo_correlated_series(CorrelatedMonteCarloSeries {
        parameters: &flat,
        base_value: 10.0,
        forecast_periods: &periods,
        path: PathId {
            run_seed: 0,
            path: 7,
        },
        node_id: "flat",
        peer_id: "peer",
        rho: 0.5,
        mc_z_cache: &cache,
    })
    .expect("deterministic child");
    assert!(shocks.values().all(|z| *z == 0.0));
    let cache = [(NodeId::new("flat"), shocks)].into_iter().collect();
    let child = ForecastSpec::Normal(DistributionParams {
        std_dev: 1.0,
        ..lognormal_params()
    });
    let err = monte_carlo_correlated_series(CorrelatedMonteCarloSeries {
        parameters: &child,
        base_value: 10.0,
        forecast_periods: &periods,
        path: PathId {
            run_seed: 0,
            path: 7,
        },
        node_id: "child",
        peer_id: "flat",
        rho: 0.5,
        mc_z_cache: &cache,
    })
    .expect_err("zero-variance peer");
    assert!(err.to_string().contains("zero variance"));
}

/// A zero standard deviation consumes no draws: the generator is where
/// it started, and the recorded shocks are zero.
#[test]
fn zero_volatility_consumes_no_draws() {
    let periods: Vec<_> = (1..=4)
        .map(|q| PeriodId::quarter(2025, q).expect("valid period fixture"))
        .collect();
    let flat = distribution(0.5, 0.0, 42);
    let reverting = MeanRevertingParams {
        std_dev: 0.0,
        ..mean_reverting_params()
    };
    for kernel in ["normal", "lognormal", "mean_reverting"] {
        let mut rng = rng_for(42, None);
        let (_, shocks) = match kernel {
            "normal" => normal_forecast_with_stream(10.0, &periods, &flat, &mut rng),
            "lognormal" => lognormal_forecast_with_stream(10.0, &periods, &flat, &mut rng),
            _ => mean_reverting_forecast_with_stream(10.0, &periods, &reverting, &mut rng),
        }
        .expect("forecast");
        check(&shocks, &periods, &[0.; 4]);
        assert!(
            (rng.normal(0.0, 1.0).expect("first draw") - NODE_Z[0]).abs() < 1e-14,
            "{kernel}"
        );
    }
}
