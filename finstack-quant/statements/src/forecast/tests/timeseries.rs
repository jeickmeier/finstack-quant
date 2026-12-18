use super::*;

// The fixed vectors are analytical trend projections and independently
// tabulated centered moving averages. The absolute tolerance permits
// floating-point accumulation over twenty horizons at levels below 400.
fn check_values(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (v, e) in actual.iter().zip(expected) {
        assert!((v - e).abs() < 1e-12, "{v} vs {e}");
    }
}

fn check_levels(
    actual: &indexmap::IndexMap<PeriodId, f64>,
    periods: &[PeriodId],
    expected: &[f64],
) {
    assert_eq!(actual.len(), expected.len());
    assert_eq!(periods.len(), expected.len());
    for (id, e) in periods.iter().zip(expected) {
        assert!(
            (actual[id] - e).abs() < 1e-12,
            "{id}, {} vs {e}",
            actual[id]
        );
    }
}

fn trend(historical: Vec<f64>, method: ForecastTrendMethod) -> TimeSeriesParams {
    TimeSeriesParams {
        historical,
        method,
        alpha: None,
        beta: None,
        phi: None,
        window: None,
        min: None,
        max: None,
    }
}

fn seasonal(historical: Vec<f64>, season_length: u64, mode: SeasonalMode) -> SeasonalParams {
    SeasonalParams {
        historical,
        season_length,
        mode,
        growth: None,
        min: None,
        max: None,
    }
}

#[test]
fn test_timeseries_forecast() {
    let params = trend(
        vec![100.0, 110.0, 120.0, 130.0],
        ForecastTrendMethod::Linear,
    );

    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
    ];

    let result =
        timeseries_forecast(&periods, &params).expect("timeseries_forecast should succeed");

    check_levels(&result, &periods, &[140., 150.]);
}

#[test]
fn test_seasonal_forecast_with_historical() {
    // Create historical data with seasonal pattern (2 years of quarterly data)
    let historical = vec![
        100.0, 90.0, 110.0, 85.0, // Year 1
        105.0, 95.0, 115.0, 90.0, // Year 2
    ];

    let params = SeasonalParams {
        growth: Some(0.02),
        ..seasonal(historical, 4, SeasonalMode::Multiplicative)
    };

    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
        PeriodId::quarter(2025, 3).expect("valid period fixture"),
        PeriodId::quarter(2025, 4).expect("valid period fixture"),
    ];

    let result = seasonal_forecast(&periods, &params).expect("seasonal_forecast should succeed");

    // Last centered trend 103.125, four normalized phase ratios, 2% growth.
    check_levels(
        &result,
        &periods,
        &[
            111.23291155919698,
            101.07653676026783,
            123.82635328566941,
            96.99910119332225,
        ],
    );
}

#[test]
fn test_linear_trend() {
    // A perfect line y = 10 t is extended exactly.
    let fit = LinearFit::of(&[10.0, 20.0, 30.0, 40.0]).unwrap();
    assert!((fit.at_step(1) - 50.0).abs() < 1e-12);
    assert!((fit.at_step(3) - 70.0).abs() < 1e-12);
}

/// At large levels the fit keeps the small trend: 1e15 + 3 t fitted on
/// centered and scaled coordinates predicts 1e15 + 3 (n + h) to the
/// spacing of doubles at 1e15 (0.125). A fit through raw sums of t y
/// (about 1e16) would lose it.
#[test]
fn linear_fit_keeps_a_small_trend_at_a_large_level() {
    let data = [
        1_000_000_000_000_003.,
        1_000_000_000_000_006.,
        1_000_000_000_000_009.,
        1_000_000_000_000_012.,
        1_000_000_000_000_015.,
        1_000_000_000_000_018.,
        1_000_000_000_000_021.,
        1_000_000_000_000_024.,
    ];
    let fit = LinearFit::of(&data).unwrap();
    for (step, expected) in [
        (1, 1_000_000_000_000_027.),
        (2, 1_000_000_000_000_030.),
        (3, 1_000_000_000_000_033.),
        (4, 1_000_000_000_000_036.),
    ] {
        assert!((fit.at_step(step) - expected).abs() <= 0.5, "{step}");
    }
    // Finite observations near the top of the range do not overflow the
    // normal sums: the mean of [1.5e308, 1.7e308] is 1.6e308.
    let extreme = LinearFit::of(&[1.5e308, 1.7e308, 1.5e308, 1.7e308]).unwrap();
    assert!((extreme.at_step(1) - 1.7e308).abs() < 1e296);
    assert!((scaled_mean(&[1.5e308, 1.7e308]).unwrap() - 1.6e308).abs() < 1.6e296);
}

/// An independent fit with noisy data: the closed-form slope and
/// intercept for t = 1..5, y = [2, 4, 5, 4, 5] are 0.6 and 2.2
/// (Sxy = 6, Sxx = 10, means 3 and 4), so step 1 is 5.8 and step 2 is 6.4.
#[test]
fn linear_fit_matches_an_independent_closed_form() {
    let fit = LinearFit::of(&[2.0, 4.0, 5.0, 4.0, 5.0]).unwrap();
    assert!((fit.at_step(1) - 5.8).abs() < 1e-12);
    assert!((fit.at_step(2) - 6.4).abs() < 1e-12);
}

#[test]
fn test_exponential_smoothing() {
    let data = vec![100.0, 110.0, 120.0, 130.0];
    let (level, trend) = double_exponential_smoothing(&data, 0.5, 0.5, 1.0);

    // Should detect upward trend
    assert_eq!(level, 130.0);
    assert_eq!(trend, 10.0);
}

fn holt_params(phi: Option<f64>) -> TimeSeriesParams {
    TimeSeriesParams {
        alpha: Some(0.3),
        beta: Some(0.1),
        phi,
        ..trend(
            vec![100.0, 110.0, 120.0, 130.0],
            ForecastTrendMethod::Exponential,
        )
    }
}

/// `phi = 1.0` must reproduce classic (undamped) Holt exactly — both the
/// smoothing recurrences and the forecast function reduce to the
/// pre-damping behavior.
#[test]
fn damped_holt_with_phi_one_matches_classic_holt() {
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
        PeriodId::quarter(2025, 3).expect("valid period fixture"),
    ];
    let undamped = timeseries_forecast(&periods, &holt_params(None)).expect("classic Holt");
    let phi_one = timeseries_forecast(&periods, &holt_params(Some(1.0))).expect("phi = 1.0 Holt");
    check_levels(&undamped, &periods, &[140., 150., 160.]);
    check_levels(&phi_one, &periods, &[140., 150., 160.]);
    for pid in &periods {
        assert!(
            (undamped[pid] - phi_one[pid]).abs() < 1e-12,
            "phi = 1.0 must be byte-identical to classic Holt at {pid:?}"
        );
    }
}

/// With `phi < 1` the h-step forecast is `ℓ + (φ + … + φ^h)·b`, which is
/// bounded above by the asymptote `ℓ + φ/(1−φ)·b` — the trend levels off
/// instead of extrapolating linearly.
#[test]
fn damped_holt_levels_off_at_asymptote() {
    let phi = 0.8;
    let periods: Vec<PeriodId> = (0..20)
        .map(|i| PeriodId::quarter(2025 + i / 4, (i % 4 + 1) as u8).expect("valid period fixture"))
        .collect();
    let damped = timeseries_forecast(&periods, &holt_params(Some(phi))).expect("damped Holt");
    let undamped = timeseries_forecast(&periods, &holt_params(None)).expect("classic Holt");

    // Rational Holt worksheet. Initial level 100 and trend 10, alpha 3/10,
    // beta 1/10 and damping 4/5 give limiting level 146.35928384.
    let (level, trend) = double_exponential_smoothing(&[100., 110., 120., 130.], 0.3, 0.1, phi);
    assert!((level - 124.2675936).abs() < 1e-12);
    assert!((trend - 5.52292256).abs() < 1e-12);
    check_levels(
        &damped,
        &periods,
        &[
            128.685931648,
            132.2206020864,
            135.04833843712,
            137.310527517696,
            139.1202787821568,
            140.56807979372545,
            141.72632060298037,
            142.65291325038427,
            143.39418736830743,
            143.98720666264595,
            144.46162209811675,
            144.8411544464934,
            145.14478032519472,
            145.38768102815578,
            145.5820015905246,
            145.7374580404197,
            145.86182320033575,
            145.9613153282686,
            146.0409090306149,
            146.1045839924919,
        ],
    );
    check_levels(
        &undamped,
        &periods,
        &[
            140., 150., 160., 170., 180., 190., 200., 210., 220., 230., 240., 250., 260., 270.,
            280., 290., 300., 310., 320., 330.,
        ],
    );
    assert!(damped[&periods[19]] < undamped[&periods[19]]);
}

#[test]
fn damped_holt_rejects_out_of_range_phi() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    for phi in [0.0, -0.5, 1.5, f64::INFINITY] {
        let err = timeseries_forecast(&periods, &holt_params(Some(phi)))
            .expect_err("out-of-range phi must be rejected");
        assert!(err.to_string().contains("phi"), "{err}");
    }
}

#[test]
fn phi_rejected_for_non_exponential_methods() {
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];
    let params = TimeSeriesParams {
        phi: Some(0.9),
        ..trend(vec![100.0, 110.0, 120.0], ForecastTrendMethod::Linear)
    };
    let err = timeseries_forecast(&periods, &params)
        .expect_err("phi on a non-exponential method must be rejected");
    assert!(err.to_string().contains("only valid with method"), "{err}");
}

#[test]
fn test_seasonal_decomposition() {
    let data = vec![
        100.0, 90.0, 110.0, 85.0, // Year 1
        105.0, 95.0, 115.0, 90.0, // Year 2
        110.0, 100.0, 120.0, 95.0, // Year 3
    ];

    let trend = centered_trend(&data, 4).expect("trend");
    let seasonal = additive_effects(&data, 4, &trend).expect("additive");

    assert_eq!(
        trend.len(),
        data.len(),
        "Trend should have same length as data"
    );
    assert_eq!(seasonal.len(), 4, "Seasonal should have 4 components");

    check_values(
        &trend,
        &[
            94.375, 95.625, 96.875, 98.125, 99.375, 100.625, 101.875, 103.125, 104.375, 105.625,
            106.875, 108.125,
        ],
    );
    check_values(&seasonal, &[5.625, -5.625, 13.125, -13.125]);
}

#[test]
fn test_seasonal_forecast_rejects_unsupported_season_start() {
    let err = serde_json::from_value::<crate::types::ForecastSpec>(serde_json::json!({
        "method": "seasonal",
        "params": {"historical": [0.0, 10.0, 0.0, 10.0], "season_length": 2, "mode": "additive", "season_start": 1},
    }))
        .expect_err("unknown parameter key must be rejected");
    assert!(err.to_string().contains("season_start"), "{err}");
}

#[test]
fn test_moving_average_forecast_has_no_half_window_lag() {
    // Perfectly linear data y = 10x with window=2: ma = 35, trend = 10.
    // The trailing MA is centered (window-1)/2 = 0.5 periods behind the
    // last observation, so the anchored projection must continue the
    // line exactly: 50, 60 (the unanchored form lagged by trend/2 = 5).
    let params = TimeSeriesParams {
        window: Some(2),
        ..trend(
            vec![10.0, 20.0, 30.0, 40.0],
            ForecastTrendMethod::MovingAverage,
        )
    };
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
    ];

    let result =
        timeseries_forecast(&periods, &params).expect("timeseries_forecast should succeed");

    assert!(
        (result[&PeriodId::quarter(2025, 1).expect("valid period fixture")] - 50.0).abs() < 1e-9
    );
    assert!(
        (result[&PeriodId::quarter(2025, 2).expect("valid period fixture")] - 60.0).abs() < 1e-9
    );
}

#[test]
fn test_timeseries_forecast_rejects_unknown_param_keys() {
    let err = serde_json::from_value::<crate::types::ForecastSpec>(serde_json::json!({
        "method": "time_series",
        "params": {"historical": [100.0, 110.0, 120.0], "method": "moving_average", "windoww": 2},
    }))
    .expect_err("unknown parameter key must be rejected");
    assert!(err.to_string().contains("windoww"), "{err}");
}

#[test]
fn test_seasonal_forecast_rejects_unknown_param_keys() {
    let err = serde_json::from_value::<crate::types::ForecastSpec>(serde_json::json!({
        "method": "seasonal",
        "params": {"historical": [100.0, 90.0, 110.0, 85.0], "season_length": 2, "mode": "additive", "seasonstart": 1},
    }))
        .expect_err("unknown parameter key must be rejected");
    assert!(err.to_string().contains("seasonstart"), "{err}");
}

#[test]
fn test_seasonal_forecast_rejects_zero_season_length() {
    let params = seasonal(vec![100.0, 90.0, 110.0, 85.0], 0, SeasonalMode::Additive);
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];

    let result = seasonal_forecast(&periods, &params);
    assert!(result.is_err(), "zero season length must be rejected");
}

#[test]
fn test_timeseries_forecast_rejects_non_finite_history_entries() {
    let params = trend(vec![100.0, f64::NAN, 110.0], ForecastTrendMethod::Linear);
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];

    let result = timeseries_forecast(&periods, &params);
    assert!(
        result.is_err(),
        "malformed historical series should fail instead of being compacted"
    );
}

#[test]
fn test_multiplicative_seasonal_forecast_preserves_relative_factors() {
    // Stable-level data with clear seasonal pattern (3 years).
    // Seasonal ratios: Q1=1.0, Q2=0.8, Q3=1.2, Q4=0.9 relative to Q1.
    let params = SeasonalParams {
        growth: Some(0.0),
        ..seasonal(
            vec![
                100.0, 80.0, 120.0, 90.0, //
                102.0, 82.0, 122.0, 92.0, //
                104.0, 84.0, 124.0, 94.0,
            ],
            4,
            SeasonalMode::Multiplicative,
        )
    };
    let periods = vec![
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        PeriodId::quarter(2025, 2).expect("valid period fixture"),
        PeriodId::quarter(2025, 3).expect("valid period fixture"),
        PeriodId::quarter(2025, 4).expect("valid period fixture"),
    ];

    let result = seasonal_forecast(&periods, &params).expect("seasonal_forecast should succeed");

    check_levels(
        &result,
        &periods,
        &[
            105.61951303939628,
            84.4764979479419,
            125.06778820152734,
            93.83620081113449,
        ],
    );
}

#[test]
fn multiplicative_mode_rejects_zero_crossing_trend() {
    // A sign-alternating series centred on zero has a zero trend; the
    // multiplicative ratio is undefined there and must fail loudly
    // instead of silently substituting identity factors.
    let params = seasonal(
        vec![-10.0, 10.0, -10.0, 10.0, -10.0, 10.0, -10.0, 10.0],
        4,
        SeasonalMode::Multiplicative,
    );
    let periods = vec![PeriodId::quarter(2025, 1).expect("valid period fixture")];

    let err = seasonal_forecast(&periods, &params)
        .expect_err("zero-crossing trend must be rejected in multiplicative mode");
    assert!(
        err.to_string().contains("additive"),
        "error should point the user at additive mode: {err}"
    );
}

fn quarters(count: u8) -> Vec<PeriodId> {
    (1..=count)
        .map(|q| PeriodId::quarter(2026, q).expect("valid period fixture"))
        .collect()
}

/// Two exact cycles of a linear trend plus a zero-sum pattern decompose
/// exactly: the centered average of `2 t + s` is `2 t` in the interior,
/// the edges extend that line, and the effects are `s`. The forecast is
/// the final trend (16 at t = 8) plus the effect of each phase.
#[test]
fn two_exact_even_cycles_recover_trend_and_effects() {
    let data = vec![5., 3., 2., 10., 13., 11., 10., 18.];
    let trend = centered_trend(&data, 4).expect("trend");
    check_values(&trend, &[2., 4., 6., 8., 10., 12., 14., 16.]);
    check_values(
        &additive_effects(&data, 4, &trend).expect("effects"),
        &[3., -1., -4., 2.],
    );
    let periods = quarters(4);
    let forecast = seasonal_forecast(&periods, &seasonal(data, 4, SeasonalMode::Additive)).unwrap();
    check_levels(&forecast, &periods, &[19., 15., 12., 18.]);
}

/// An odd season length weights its `m` observations equally:
/// `3 t + s` with `s = [-1, 0, 1]` over two cycles has trend `3 t`.
#[test]
fn two_exact_odd_cycles_recover_trend_and_effects() {
    let data = vec![2., 6., 10., 11., 15., 19.];
    let trend = centered_trend(&data, 3).expect("trend");
    check_values(&trend, &[3., 6., 9., 12., 15., 18.]);
    check_values(
        &additive_effects(&data, 3, &trend).expect("effects"),
        &[-1., 0., 1.],
    );
    let periods = quarters(4);
    let forecast = seasonal_forecast(&periods, &seasonal(data, 3, SeasonalMode::Additive)).unwrap();
    check_levels(&forecast, &periods, &[17., 18., 19., 17.]);
}

/// A tiny edge slope is kept as computed, not snapped to zero.
#[test]
fn edge_slopes_are_not_snapped_to_zero() {
    let data = [1e-12, 2e-12, 3e-12, 4e-12, 5e-12, 6e-12, 7e-12, 8e-12];
    let trend = centered_trend(&data, 4).expect("trend");
    assert!(trend[7] > trend[6] && trend[0] < trend[1], "{trend:?}");
    assert!((trend[7] - 8e-12).abs() < 1e-24);
}

/// Multiplicative factors are non-negative ratios normalized to average
/// one. A zero observation is valid: the pattern [0, 20, 30, 50] around
/// a level of 25 has factors [0, 0.8, 1.2, 2.0].
#[test]
fn multiplicative_mode_accepts_a_zero_observation() {
    let data = vec![0.0, 20.0, 30.0, 50.0, 0.0, 20.0, 30.0, 50.0];
    let trend = centered_trend(&data, 4).expect("trend");
    let factors = multiplicative_factors(&data, 4, &trend).expect("factors");
    check_values(&factors, &[0., 0.8, 1.2, 2.]);
    let periods = quarters(4);
    let grown = SeasonalParams {
        growth: Some(0.1),
        ..seasonal(data, 4, SeasonalMode::Multiplicative)
    };
    let forecast = seasonal_forecast(&periods, &grown).unwrap();
    // The trend of 25 grows 10% per slot before the factor applies.
    check_levels(&forecast, &periods, &[0., 24.2, 39.93, 73.205]);
}

/// A negative trend with observations of that sign is a valid
/// multiplicative series; an observation of the other sign is not, and
/// neither is growth at or below -100%.
#[test]
fn multiplicative_mode_states_its_sign_domain() {
    let periods = quarters(4);
    let negative = vec![-10.0, -20.0, -30.0, -40.0, -10.0, -20.0, -30.0, -40.0];
    let forecast = seasonal_forecast(
        &periods,
        &seasonal(negative, 4, SeasonalMode::Multiplicative),
    )
    .unwrap();
    for (period, expected) in periods.iter().zip([-10.0, -20.0, -30.0, -40.0]) {
        assert!((forecast[period] - expected).abs() < 1e-9);
    }
    let mixed = vec![-1.0, 20.0, 30.0, 51.0, -1.0, 20.0, 30.0, 51.0];
    let error = seasonal_forecast(&periods, &seasonal(mixed, 4, SeasonalMode::Multiplicative))
        .expect_err("an observation against the trend's sign");
    assert!(error.to_string().contains("sign of the trend"), "{error}");
    let collapsing = SeasonalParams {
        growth: Some(-1.0),
        ..seasonal(vec![1.0; 8], 4, SeasonalMode::Multiplicative)
    };
    assert!(seasonal_forecast(&periods, &collapsing).is_err());
}
