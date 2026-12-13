use super::*;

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

    // Should continue linear trend
    assert!(result[&PeriodId::quarter(2025, 1).expect("valid period fixture")] > 130.0);
    assert!(
        result[&PeriodId::quarter(2025, 2).expect("valid period fixture")]
            > result[&PeriodId::quarter(2025, 1).expect("valid period fixture")]
    );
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

    assert!(result.len() == 4);

    let q1 = result[&PeriodId::quarter(2025, 1).expect("valid period fixture")];
    let q2 = result[&PeriodId::quarter(2025, 2).expect("valid period fixture")];
    assert!(q1 > 0.0, "Q1 should be positive");
    assert!(q2 > 0.0, "Q2 should be positive");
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
    let data: Vec<f64> = (1..=8).map(|t| 1e15 + 3.0 * f64::from(t)).collect();
    let fit = LinearFit::of(&data).unwrap();
    for step in 1..=4_usize {
        let expected = 1e15 + 3.0 * (8 + step) as f64;
        assert!((fit.at_step(step) - expected).abs() <= 0.5, "{step}");
    }
    // Finite observations near the top of the range do not overflow the
    // normal sums: the mean of [1.5e308, 1.7e308] is 1.6e308.
    let extreme = LinearFit::of(&[1.5e308, 1.7e308, 1.5e308, 1.7e308]).unwrap();
    assert!(extreme.at_step(1).is_finite());
    assert!((scaled_mean(&[1.5e308, 1.7e308]).unwrap() / 1.6e308 - 1.0).abs() < 1e-12);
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
    assert!(level > 120.0);
    assert!(trend > 0.0);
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

    // Recompute the asymptote from the damped smoothing state.
    let (level, trend) = double_exponential_smoothing(&[100.0, 110.0, 120.0, 130.0], 0.3, 0.1, phi);
    let asymptote = level + trend * phi / (1.0 - phi);

    let last = periods[periods.len() - 1];
    assert!(
        damped[&last] < undamped[&last],
        "damping must pull long-horizon forecasts below the linear extrapolation"
    );
    assert!(
        damped[&last] <= asymptote + 1e-9,
        "damped forecast {:.6} must stay below its asymptote {asymptote:.6}",
        damped[&last]
    );
    // The 20-step forecast should be close to (but not beyond) the asymptote.
    assert!(
        (asymptote - damped[&last]) / asymptote.abs() < 0.05,
        "20-step damped forecast should approach the asymptote"
    );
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

    let seasonal_sum: f64 = seasonal.iter().sum();
    assert!(
        seasonal_sum.abs() < 1.0,
        "Seasonal components should sum to near zero"
    );

    let seasonal_max = seasonal.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b));
    let seasonal_min = seasonal.iter().fold(f64::INFINITY, |a, &b| a.min(b));
    assert!(
        seasonal_max > seasonal_min,
        "Seasonal should have variation"
    );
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

    let q1 = result[&PeriodId::quarter(2025, 1).expect("valid period fixture")];
    let q2 = result[&PeriodId::quarter(2025, 2).expect("valid period fixture")];
    let q3 = result[&PeriodId::quarter(2025, 3).expect("valid period fixture")];
    let q4 = result[&PeriodId::quarter(2025, 4).expect("valid period fixture")];

    assert!((q2 / q1 - 0.8).abs() < 0.05, "q2/q1={}", q2 / q1);
    assert!((q3 / q1 - 1.2).abs() < 0.05, "q3/q1={}", q3 / q1);
    assert!((q4 / q1 - 0.9).abs() < 0.05, "q4/q1={}", q4 / q1);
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
    let pattern = [3.0, -1.0, -4.0, 2.0];
    let data: Vec<f64> = (0..8)
        .map(|i| 2.0 * (i + 1) as f64 + pattern[i % 4])
        .collect();
    let trend = centered_trend(&data, 4).expect("trend");
    for (i, value) in trend.iter().enumerate() {
        assert!((value - 2.0 * (i + 1) as f64).abs() < 1e-12, "{i}: {value}");
    }
    let effects = additive_effects(&data, 4, &trend).expect("effects");
    for (effect, expected) in effects.iter().zip(pattern) {
        assert!((effect - expected).abs() < 1e-12);
    }
    let periods = quarters(4);
    let forecast = seasonal_forecast(&periods, &seasonal(data, 4, SeasonalMode::Additive)).unwrap();
    for (period, expected) in periods.iter().zip(pattern) {
        assert!((forecast[period] - (16.0 + expected)).abs() < 1e-12);
    }
}

/// An odd season length weights its `m` observations equally:
/// `3 t + s` with `s = [-1, 0, 1]` over two cycles has trend `3 t`.
#[test]
fn two_exact_odd_cycles_recover_trend_and_effects() {
    let pattern = [-1.0, 0.0, 1.0];
    let data: Vec<f64> = (0..6)
        .map(|i| 3.0 * (i + 1) as f64 + pattern[i % 3])
        .collect();
    let trend = centered_trend(&data, 3).expect("trend");
    for (i, value) in trend.iter().enumerate() {
        assert!((value - 3.0 * (i + 1) as f64).abs() < 1e-12, "{i}: {value}");
    }
    let periods = quarters(4);
    let forecast = seasonal_forecast(&periods, &seasonal(data, 3, SeasonalMode::Additive)).unwrap();
    // Phase continues from the history: steps 1..4 are phases 0, 1, 2, 0.
    for (period, expected) in periods.iter().zip([17.0, 18.0, 19.0, 17.0]) {
        assert!((forecast[period] - expected).abs() < 1e-12);
    }
}

/// A tiny edge slope is kept as computed, not snapped to zero.
#[test]
fn edge_slopes_are_not_snapped_to_zero() {
    let data: Vec<f64> = (0..8).map(|i| 1e-12 * (i + 1) as f64).collect();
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
    for (factor, expected) in factors.iter().zip([0.0, 0.8, 1.2, 2.0]) {
        assert!((factor - expected).abs() < 1e-12);
    }
    let periods = quarters(4);
    let grown = SeasonalParams {
        growth: Some(0.1),
        ..seasonal(data, 4, SeasonalMode::Multiplicative)
    };
    let forecast = seasonal_forecast(&periods, &grown).unwrap();
    // The trend of 25 grows 10% per slot before the factor applies.
    for (h, (period, factor)) in periods.iter().zip([0.0, 0.8, 1.2, 2.0]).enumerate() {
        let expected = 25.0 * 1.1_f64.powi(h as i32 + 1) * factor;
        assert!((forecast[period] - expected).abs() < 1e-9);
    }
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
