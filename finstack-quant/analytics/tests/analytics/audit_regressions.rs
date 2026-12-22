//! Numerical and boundary regressions for analytics kernels.
use finstack_quant_analytics::{
    CagrDayCount, Performance, max_drawdown, sharpe, sortino, volatility,
};
use finstack_quant_core::dates::{Date, DayCountContext, PeriodKind};
use finstack_quant_test_utils::assert::{matches_risk_abs, matches_risk_rel};
use serde_json::json;
use time::{Duration, Month};

fn dates(n: usize) -> Vec<Date> {
    let start = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    (0..n).map(|i| start + Duration::days(i as i64)).collect()
}

fn panel(returns: Vec<f64>, frequency: PeriodKind) -> Performance {
    Performance::new(&crate::support::returns_panel(
        Date::from_calendar_date(2023, Month::December, 31).unwrap(),
        dates(returns.len()),
        vec![returns],
        vec!["A".into()],
        Some("A"),
        frequency,
    ))
    .unwrap()
}

#[test]
fn daily_sharpe_keeps_small_excess_and_january_close() {
    use time::macros::date;
    // 90-digit decimal sample dispersion and arithmetic excess on exact
    // binary64 observations, daily geometric cash zero and 252 periods.
    let perf = Performance::new(&crate::support::returns_panel(
        date!(2024 - 12 - 31),
        vec![
            date!(2025 - 01 - 02),
            date!(2025 - 01 - 03),
            date!(2025 - 01 - 06),
        ],
        vec![vec![0.01, -0.01, 1e-20]],
        vec!["A".into()],
        Some("A"),
        PeriodKind::Daily,
    ))
    .expect("daily performance");
    let scalar = perf.sharpe(0.0).unwrap();
    let rolling = perf.rolling_sharpe(0, 3, 0.0).unwrap();
    assert_eq!(rolling.dates, [date!(2025 - 01 - 06)]);
    assert_eq!(rolling.values.len(), 1);
    for actual in [scalar[0], rolling.values[0]] {
        assert!(
            matches_risk_abs(actual, 5.291502622129181e-18, 2, 10_u128.pow(32), true),
            "{actual:e}"
        );
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
}

fn assert_rolling_risk_matches(actual: f64, expected: f64) {
    assert!(
        matches_risk_rel(actual, expected, 1, 100_000_000, false),
        "rolling={actual}, reference={expected}"
    );
}

fn assert_sortino_matches(actual: f64, expected: f64) {
    // Preserve Sortino's historical absolute tolerance near zero.
    if expected.abs() < 1e-8 {
        close(actual, expected);
    } else if expected.is_nan() {
        assert!(actual.is_nan(), "rolling={actual}, reference={expected}");
    } else if !expected.is_finite() {
        assert_eq!(actual, expected);
    } else {
        assert!(
            (actual / expected - 1.0).abs() < 1e-8,
            "rolling={actual}, reference={expected}"
        );
    }
}

// Independently tabulated on the exact binary64 inputs with Python Decimal
// (70 digits), using sample SD, population lower partial moment, intercept
// OLS and 252 periods. The CSV columns after the inputs contain two entry
// windows, one repeated constant-window control, then every exit window.
// Each row is a case. NaN and signed infinity are explicit expectations.
fn controls(line: &str) -> (usize, Vec<f64>) {
    let mut cells = line.split(',');
    let window = cells.next().unwrap().parse().unwrap();
    (window, cells.map(|s| s.parse().unwrap()).collect())
}
#[test]
fn rolling_risk_recovers_after_outliers_leave_constant_windows() {
    let cases = include_str!("../data/rolling_risk.csv");
    assert_eq!(cases.lines().count(), 20);
    for line in cases.lines() {
        let (window, data) = controls(line);
        assert_eq!(data.len(), 15);
        let level = data[0];
        let mut returns = vec![level; window + 1100];
        returns[0] = -0.1;
        returns[1] = -0.2;
        // Cross a scheduled rebuild and then resume varying returns.
        returns.extend([0.02, -0.03, 0.01, -0.01]);
        let perf = panel(returns.clone(), PeriodKind::Daily);
        let vol = perf.rolling_volatility(0, window).unwrap();
        let ratio = perf.rolling_sharpe(0, window, 0.0).unwrap();
        assert_eq!(vol.dates, dates(returns.len())[window - 1..]);
        assert_eq!(ratio.dates, vol.dates);
        assert_eq!(vol.values.len(), 1105);
        assert_eq!(ratio.values.len(), 1105);
        let targets: Vec<_> = data[1..].as_chunks::<2>().0.iter().collect();
        assert_eq!(targets.len(), 7);
        let expected = targets[..2]
            .iter()
            .copied()
            .chain(std::iter::repeat_n(targets[2], 1099))
            .chain(targets[3..].iter().copied());
        for (i, target) in expected.enumerate() {
            let slice = &returns[i..i + window];
            assert_rolling_risk_matches(vol.values[i], target[0]);
            assert_rolling_risk_matches(ratio.values[i], target[1]);
            assert_rolling_risk_matches(volatility(slice, 252.0).unwrap(), target[0]);
            assert_rolling_risk_matches(sharpe(slice, 0.0, 252.0).unwrap(), target[1]);
        }
    }
}

#[test]
fn rolling_risk_preserves_small_nonzero_variance_after_outliers_leave() {
    for (returns, sd) in [
        (vec![0.1, -0.1, 1e-10, 2e-10, 3e-10], 1.5874507866387544e-9),
        (vec![0.1, -0.1, 1e-18, 2e-18, 3e-18], 1.5874507866387544e-17),
    ] {
        let perf = panel(returns.clone(), PeriodKind::Daily);
        let vol = perf.rolling_volatility(0, 3).unwrap();
        let ratio = perf.rolling_sharpe(0, 3, 0.0).unwrap();
        assert_eq!(vol.dates, dates(5)[2..]);
        assert_eq!(ratio.dates, vol.dates);
        assert_eq!(vol.values.len(), 3);
        assert_eq!(ratio.values.len(), 3);
        assert_rolling_risk_matches(vol.values[2], sd);
        assert_rolling_risk_matches(volatility(&returns[2..], 252.).unwrap(), sd);
        assert_rolling_risk_matches(ratio.values[2], 31.74901573277509);
        assert_rolling_risk_matches(sharpe(&returns[2..], 0., 252.).unwrap(), 31.74901573277509);
    }
}

#[test]
fn sortino_preserves_exact_reward_cancellation_after_a_refit() {
    // rolling_sortino.csv, W21, MAR 0. The binary64 values for twenty
    // 0.001 observations and one -0.02 sum to exactly zero. The loss gives
    // positive downside risk, so this is a measured zero, not 0/0.
    let mut returns = vec![-0.03, -0.01];
    returns.extend(std::iter::repeat_n(0.001, 1119));
    returns.push(-0.02);
    let direct = sortino(&returns[1101..], 0., 252.).unwrap();
    let rolling = panel(returns, PeriodKind::Daily)
        .rolling_sortino(0, 21, 0.)
        .unwrap();
    assert_eq!(rolling.values.len(), 1102);
    assert_eq!(direct.to_bits(), 0);
    assert_eq!(rolling.values[1101].to_bits(), 0);
}

#[test]
fn rolling_risk_sortino_recovers_after_large_losses_leave() {
    let cases = include_str!("../data/rolling_sortino.csv");
    assert_eq!(cases.lines().count(), 40);
    for line in cases.lines() {
        let (window, data) = controls(line);
        assert_eq!(data.len(), 13);
        let mar = data[0];
        let mut returns = vec![data[1]; window + 1100];
        returns[..2].copy_from_slice(&data[2..4]);
        returns.extend_from_slice(&data[4..7]);
        let perf = panel(returns.clone(), PeriodKind::Daily);
        let rolling = perf.rolling_sortino(0, window, mar).unwrap();
        assert_eq!(rolling.dates, dates(returns.len())[window - 1..]);
        assert_eq!(rolling.values.len(), 1104);
        let targets = &data[7..];
        assert_eq!(targets.len(), 6);
        let expected = targets[..2]
            .iter()
            .copied()
            .chain(std::iter::repeat_n(targets[2], 1099))
            .chain(targets[3..].iter().copied());
        for (i, target) in expected.enumerate() {
            assert_sortino_matches(rolling.values[i], target);
            assert_sortino_matches(sortino(&returns[i..i + window], mar, 252.).unwrap(), target);
        }
    }
}

#[test]
fn rolling_greeks_matches_fresh_windows_across_constant_benchmark_spans() {
    let cases = include_str!("../data/rolling_greeks.csv");
    assert_eq!(cases.lines().count(), 20);
    for line in cases.lines() {
        let (window, data) = controls(line);
        assert_eq!(data.len(), 47);
        let level = data[0];
        let n = window + 150;
        let mut benchmark = vec![level; n];
        benchmark[0] = 0.02;
        benchmark[1] = -0.03;
        // Stay constant across multiple scheduled rebuilds, then resume
        // moving so the regression must recover immediately.
        for (i, value) in benchmark.iter_mut().enumerate().skip(window + 130) {
            *value += (i % 7) as f64 * 0.001;
        }
        let returns: Vec<f64> = (0..n).map(|i| (i % 7) as f64 * 0.001 - 0.003).collect();
        let grid = dates(n);
        let mut perf = Performance::new(&crate::support::returns_panel(
            Date::from_calendar_date(2023, Month::December, 31).unwrap(),
            grid.clone(),
            vec![benchmark, returns],
            vec!["B".into(), "P".into()],
            Some("B"),
            PeriodKind::Daily,
        ))
        .unwrap();
        let rolling = perf.rolling_greeks(1, window, 0.02).unwrap();
        assert_eq!(rolling.dates, grid[window - 1..]);
        assert_eq!(rolling.betas.len(), 151);
        assert_eq!(rolling.alphas.len(), 151);
        let targets: Vec<_> = data[1..].as_chunks::<2>().0.iter().collect();
        assert_eq!(targets.len(), 23);
        let expected = targets[..2]
            .iter()
            .copied()
            .chain(std::iter::repeat_n(targets[2], 129))
            .chain(targets[3..].iter().copied());
        for (start, target) in expected.enumerate() {
            perf.reset_date_range(grid[start], grid[start + window - 1])
                .unwrap();
            let fresh = &perf.greeks(0.02).unwrap()[1];
            for (value, control) in [
                (rolling.alphas[start], target[0]),
                (rolling.betas[start], target[1]),
                (fresh.alpha, target[0]),
                (fresh.beta, target[1]),
            ] {
                if control.is_nan() {
                    assert!(value.is_nan());
                } else {
                    assert!(
                        (value - control).abs() < 1e-10,
                        "{window}, {level}, {start}: {value} vs {control}"
                    );
                }
            }
        }
    }
}

#[test]
fn rolling_greeks_reproduced_three_observation_window_is_undefined() {
    let perf = Performance::new(&crate::support::returns_panel(
        Date::from_calendar_date(2023, Month::December, 31).unwrap(),
        dates(5),
        vec![
            vec![0.02, -0.03, 0.001, 0.001, 0.001],
            vec![0.04, -0.06, 0.01, 0.02, 0.03],
        ],
        vec!["B".into(), "P".into()],
        Some("B"),
        PeriodKind::Daily,
    ))
    .unwrap();
    let rolling = perf.rolling_greeks(1, 3, 0.0).unwrap();
    assert!(rolling.betas[2].is_nan());
    assert!(rolling.alphas[2].is_nan());
}

#[test]
fn rolling_greeks_preserves_small_nonzero_benchmark_variance() {
    for (b, r) in [
        (
            [0.0, 1e-18, 2e-18, 3e-18, 4e-18, 5e-18, 6e-18],
            [0.0, 2e-18, 4e-18, 6e-18, 8e-18, 1e-17, 1.2e-17],
        ),
        (
            [
                0.001,
                0.0010000001,
                0.0010000002,
                0.0010000003,
                0.0010000004,
                0.0010000005,
                0.0010000006,
            ],
            [
                0.002,
                0.0020000002,
                0.0020000004,
                0.0020000006,
                0.0020000008,
                0.002000001,
                0.0020000012,
            ],
        ),
    ] {
        let mut benchmark: Vec<_> = b.into_iter().cycle().take(160).collect();
        benchmark[..2].copy_from_slice(&[0.02, -0.03]);
        let mut returns: Vec<_> = r.into_iter().cycle().take(160).collect();
        returns[..2].copy_from_slice(&[0.04, -0.06]);
        let perf = Performance::new(&crate::support::returns_panel(
            Date::from_calendar_date(2023, Month::December, 31).unwrap(),
            dates(benchmark.len()),
            vec![benchmark, returns],
            vec!["B".into(), "P".into()],
            Some("B"),
            PeriodKind::Daily,
        ))
        .unwrap();
        let rolling = perf.rolling_greeks(1, 3, 0.0).unwrap();
        assert_eq!(rolling.dates, dates(160)[2..]);
        assert_eq!(rolling.betas.len(), 158);
        assert_eq!(rolling.alphas.len(), 158);
        for (&beta, &alpha) in rolling.betas.iter().zip(&rolling.alphas) {
            close(beta, 2.0);
            close(alpha, 0.0);
        }
    }
}

#[test]
fn tail_mass_is_exact_with_ties_and_fractional_observations() {
    let mut returns = vec![0.0; 100];
    returns[0] = -0.2;
    let perf = panel(returns.clone(), PeriodKind::Daily);
    close(perf.expected_shortfall(0.95).unwrap()[0], -0.04);
    returns[1] = 0.25;
    close(
        panel(returns, PeriodKind::Daily).cdar(0.95).unwrap()[0],
        -0.04,
    );
    let fractional = panel(vec![-0.2, -0.1, 0.1, 0.2], PeriodKind::Daily);
    close(
        fractional.expected_shortfall(0.625).unwrap()[0],
        -0.16666666666666666,
    );
    close(fractional.expected_shortfall(0.99).unwrap()[0], -0.2);
}

#[test]
fn invalid_scalar_inputs_do_not_report_zero_risk() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(max_drawdown(&[invalid, -0.2]).is_err());
        assert!(max_drawdown(&[-0.2, invalid]).is_err());
        assert!(sortino(&[invalid, 0.01], 0.0, 252.0).is_err());
        assert!(sortino(&[0.0, 0.0], invalid, 252.0).is_err());
        for error in [
            sharpe(&[0.0, 0.0], invalid, 252.0).unwrap_err(),
            panel(vec![0.0, 0.0], PeriodKind::Daily)
                .sharpe(invalid)
                .unwrap_err(),
        ] {
            assert!(matches!(error, finstack_quant_core::Error::Validation(msg)
                if msg.contains("annual-effective cash")));
        }
    }
}

#[test]
fn singleton_ratios_agree_across_entry_points() {
    let perf = panel(vec![0.01, 0.02], PeriodKind::Daily);
    assert!(sharpe(&[0.01], 0.0, 252.0).unwrap().is_nan());
    assert!(sortino(&[0.01], 0.0, 252.0).unwrap().is_nan());
    assert!(panel(vec![0.01], PeriodKind::Daily).sharpe(0.0).unwrap()[0].is_nan());
    let rolling = perf.rolling_sharpe(0, 1, 0.0).unwrap();
    assert_eq!(rolling.dates, dates(2));
    assert!(rolling.values.iter().all(|v| v.is_nan()));
    assert!(
        perf.rolling_sortino(0, 1, 0.0)
            .unwrap()
            .values
            .iter()
            .all(|v| v.is_nan())
    );
}

#[test]
fn constructors_reject_duplicate_identity_and_unrepresentable_returns() {
    for prices in [vec![1e-300, 1e300], vec![1e300, 1e-300]] {
        assert!(
            Performance::new(&crate::support::prices_panel(
                dates(2),
                vec![prices],
                vec!["A".into()],
                None,
                PeriodKind::Daily
            ))
            .is_err()
        );
    }
    let names = vec!["A".into(), "A".into()];
    assert!(
        Performance::new(&crate::support::returns_panel(
            Date::from_calendar_date(2023, Month::December, 31).unwrap(),
            dates(2),
            vec![vec![0.01; 2]; 2],
            names.clone(),
            None,
            PeriodKind::Daily
        ))
        .is_err()
    );
    assert!(
        Performance::new(&crate::support::prices_panel(
            dates(2),
            vec![vec![100.0, 101.0]; 2],
            names,
            None,
            PeriodKind::Daily
        ))
        .is_err()
    );
}

#[test]
fn restored_state_is_validated_and_caches_are_recomputed() {
    let perf = panel(vec![-0.2, 0.25, 0.01], PeriodKind::Daily);
    let state = serde_json::to_value(&perf).unwrap();
    assert!(state.get("drawdowns").is_none());
    assert!(state.get("active_window_drawdowns").is_none());
    let mut changed = state.clone();
    changed["returns"][0][0] = json!(-0.3);
    let restored: Performance = serde_json::from_value(changed).unwrap();
    close(restored.max_drawdown().unwrap()[0], -0.3);
    for (key, value) in [
        ("drawdowns", json!([[0.0, 0.0, 0.0]])),
        ("benchmark_idx", json!(99)),
        ("start_idx", json!(99)),
        ("end_idx", json!(99)),
        ("return_spans", json!([{"start":0,"end":99}])),
        ("returns", json!([[-1.0, 0.25, 0.01]])),
        ("returns", json!([[null, 0.25, 0.01]])),
    ] {
        let mut invalid = state.clone();
        invalid[key] = value;
        assert!(
            serde_json::from_value::<Performance>(invalid).is_err(),
            "accepted {key}"
        );
    }
}

#[test]
fn ragged_window_round_trip_preserves_alignment_and_initial_dates() {
    let mut perf = Performance::new(&crate::support::returns_panel(
        Date::from_calendar_date(2023, Month::December, 31).unwrap(),
        dates(4),
        vec![
            vec![0.01, -0.1, 0.2, 0.01],
            vec![f64::NAN, -0.2, 0.25, f64::NAN],
        ],
        vec!["A".into(), "B".into()],
        Some("B"),
        PeriodKind::Daily,
    ))
    .unwrap();
    perf.reset_date_range(dates(4)[1], dates(4)[2]).unwrap();
    let restored: Performance =
        serde_json::from_str(&serde_json::to_string(&perf).unwrap()).unwrap();
    assert_eq!(restored.get_active_dates(), perf.get_active_dates());
    assert_eq!(restored.get_returns(), perf.get_returns());
    assert_eq!(
        restored.max_drawdown().unwrap(),
        perf.max_drawdown().unwrap()
    );
    assert_eq!(
        restored.drawdown_details(1, 5).unwrap(),
        perf.drawdown_details(1, 5).unwrap()
    );
    assert_eq!(restored.get_benchmark_idx(), Some(1));
}

#[test]
fn initial_drawdown_uses_known_peak_date_in_full_and_windowed_panels() {
    let ds = dates(4);
    let mut perf = Performance::new(&crate::support::prices_panel(
        ds.clone(),
        vec![vec![100.0, 50.0, 100.0, 110.0]],
        vec!["A".into()],
        None,
        PeriodKind::Daily,
    ))
    .unwrap();
    for windowed in [false, true] {
        if windowed {
            perf.reset_date_range(ds[1], ds[2]).unwrap();
        }
        let episode = &perf.drawdown_details(0, 5).unwrap()[0];
        assert_eq!(episode.start, ds[0]);
        assert_eq!(episode.end, Some(ds[2]));
        assert_eq!(episode.duration_days, 2);
        assert_eq!(perf.max_drawdown_duration().unwrap(), vec![Some(2)]);
    }
}

#[test]
fn m_squared_self_comparison_has_no_cash_basis_residual() {
    let perf = panel(vec![0.01, -0.02, 0.03, 0.01], PeriodKind::Monthly);
    for cash in [0.0, 0.02, 0.12] {
        close(perf.m_squared(cash).unwrap()[0], 0.09);
    }
}

#[test]
fn neutral_periods_do_not_change_binary_kelly_fraction() {
    let decisive = panel(vec![0.02, 0.02, -0.01], PeriodKind::Daily)
        .period_stats(0, PeriodKind::Daily, None)
        .unwrap();
    let neutral = panel(vec![0.02, 0.02, -0.01, 0.0], PeriodKind::Daily)
        .period_stats(0, PeriodKind::Daily, None)
        .unwrap();
    close(decisive.kelly_risk_fraction, 0.5);
    close(neutral.kelly_risk_fraction, decisive.kelly_risk_fraction);
    close(neutral.win_rate, 0.5);
}

#[test]
fn constant_response_fit_statistics_remain_undefined() {
    for n in [3, 5, 29, 57, 58] {
        let perf = panel(vec![0.01; n], PeriodKind::Daily);
        let factors: Vec<f64> = (0..n).map(|i| i as f64 * 0.001).collect();
        let fit = perf.multi_factor_greeks(0, &[&factors], 0.0).unwrap();
        assert!(
            fit.r_squared.is_nan(),
            "finite R-squared for {n} constant observations"
        );
        assert!(fit.adjusted_r_squared.is_nan());
        let restored: finstack_quant_analytics::MultiFactorResult =
            serde_json::from_str(&serde_json::to_string(&fit).unwrap()).unwrap();
        assert!(restored.r_squared.is_nan());
    }
}

#[test]
fn cagr_annualizes_log_growth_before_reconstructing_terminal_wealth() {
    // Scalar CAGR cannot report -1 for positive remaining wealth.
    let partial = panel(
        vec![-0.9999999990686774, -0.9999999990686774],
        PeriodKind::Daily,
    );
    assert!(
        partial
            .cagr(CagrDayCount::default(), DayCountContext::default())
            .is_err()
    );
    let terminal = panel(vec![0.1, -1.0], PeriodKind::Daily);
    assert_eq!(
        terminal
            .cagr(CagrDayCount::default(), DayCountContext::default())
            .unwrap(),
        [-1.0]
    );
    let grid: Vec<Date> = (2001..=2020)
        .map(|year| Date::from_calendar_date(year, Month::January, 1).unwrap())
        .collect();
    let perf = Performance::new(&crate::support::returns_panel(
        Date::from_calendar_date(2000, Month::January, 1).unwrap(),
        grid,
        vec![vec![-0.9; 20]],
        vec!["A".into()],
        None,
        PeriodKind::Annual,
    ))
    .unwrap();
    // The 20-year wealth is 1e-20, but the annual growth factor remains 0.1.
    let expected = -0.8998422723804015; // Actual/365, 7305 days.
    close(
        perf.cagr(CagrDayCount::default(), DayCountContext::default())
            .unwrap()[0],
        expected,
    );

    let overflow = Performance::new(&crate::support::returns_panel(
        Date::from_calendar_date(2020, Month::January, 1).unwrap(),
        vec![
            Date::from_calendar_date(2021, Month::January, 1).unwrap(),
            Date::from_calendar_date(2022, Month::January, 1).unwrap(),
        ],
        vec![vec![1e200; 2]],
        vec!["A".into()],
        None,
        PeriodKind::Annual,
    ))
    .unwrap();
    let result = overflow
        .cagr(CagrDayCount::default(), DayCountContext::default())
        .unwrap()[0];
    let expected = 5.326012590769781e+199; // Actual/365, 731 days.
    assert!(result.is_finite());
    assert!((result / expected - 1.0).abs() < 1e-12);
}

#[test]
fn identical_paths_have_zero_relative_wealth_at_extreme_absolute_wealth() {
    for returns in [vec![-0.9; 20], vec![1e300; 4]] {
        let perf = Performance::new(&crate::support::returns_panel(
            Date::from_calendar_date(2023, Month::December, 31).unwrap(),
            dates(returns.len()),
            vec![returns.clone(), returns],
            vec!["BENCH".into(), "PORT".into()],
            Some("BENCH"),
            PeriodKind::Daily,
        ))
        .unwrap();
        assert!(
            perf.cumulative_returns_outperformance()
                .unwrap()
                .iter()
                .flatten()
                .all(|&relative| relative == 0.0)
        );
    }
}

#[test]
fn drawdowns_remain_finite_when_absolute_wealth_overflows() {
    let perf = panel(vec![1e300, 1e300, -0.5, 0.0], PeriodKind::Daily);
    let drawdown = &perf.get_drawdown_series()[0];
    close(drawdown[0], 0.0);
    close(drawdown[1], 0.0);
    close(drawdown[2], -0.5);
    close(drawdown[3], -0.5);
    close(perf.max_drawdown().unwrap()[0], -0.5);
    let episodes = perf.drawdown_details(0, 5).unwrap();
    assert_eq!(episodes.len(), 1);
    close(episodes[0].max_drawdown, -0.5);
    assert_eq!(episodes[0].start, dates(4)[1]);
    assert_eq!(episodes[0].end, None);
    assert_eq!(perf.max_drawdown_duration().unwrap(), vec![Some(2)]);
}

#[test]
fn positive_near_wipeout_growth_is_not_exact_wipeout() {
    let near_wipeout = -0.9999999999999999_f64;
    let perf = panel(
        vec![near_wipeout, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        PeriodKind::Daily,
    );
    let expected = -0.9898684409792889;
    close(perf.geometric_mean().unwrap()[0], expected);
    assert!(perf.geometric_mean().unwrap()[0] > -1.0);
}

#[test]
fn compounded_metrics_preserve_returns_smaller_than_machine_epsilon() {
    let movement = 1e-18;
    let perf = panel(vec![movement, movement], PeriodKind::Daily);
    assert!((perf.cumulative_returns().unwrap()[0][1] - 2e-18).abs() < 2e-30);
    assert!((perf.geometric_mean().unwrap()[0] / movement - 1.0).abs() < 1e-12);
    let excess = perf.excess_returns(&[movement; 2]).unwrap();
    let expected = 9.96031746031746e-19;
    assert!((excess[0][0] / expected - 1.0).abs() < 1e-12);
}

#[test]
fn rolling_returns_preserve_tiny_windows_after_positive_outlier_leaves() {
    let movement = 1e-18;
    let mut returns = vec![0.1];
    returns.extend((0..1110).map(|i| if i % 2 == 0 { movement } else { -movement }));
    let perf = panel(returns.clone(), PeriodKind::Daily);
    let singleton = perf.rolling_returns(0, 1).unwrap();
    assert_eq!(singleton.dates, dates(returns.len()));
    assert_eq!(singleton.values.len(), 1111);
    for (&actual, &expected) in singleton.values.iter().zip(&returns) {
        assert!((actual / expected - 1.0).abs() < 1e-12);
    }

    let rolling = perf.rolling_returns(0, 3).unwrap();
    assert_eq!(rolling.dates, dates(returns.len())[2..]);
    assert_eq!(rolling.values.len(), 1109);
    close(rolling.values[0], 0.1);
    // At this scale the product correction is below f64 resolution: each
    // alternating three-return window compounds to its first return.
    // The series also crosses the scheduled accumulator rebuild.
    for (pair, expected) in rolling.values[1..]
        .iter()
        .zip([1e-18, -1e-18].into_iter().cycle())
    {
        assert!((pair - expected).abs() < 1e-30);
    }
}

#[test]
fn drawdown_ratios_propagate_invalid_cash_before_zero_risk_sentinels() {
    for returns in [vec![0.1, 0.2], vec![0.0, 0.0], vec![-0.1, 0.2]] {
        let perf = panel(returns, PeriodKind::Daily);
        for cash in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(perf.sterling_ratio(cash, 5).is_err());
            assert!(perf.burke_ratio(cash).is_err());
            assert!(perf.pain_ratio(cash).is_err());
        }
    }
    let positive = panel(vec![0.1, 0.2], PeriodKind::Daily);
    assert_eq!(positive.calmar().unwrap()[0], f64::INFINITY);
    assert_eq!(positive.martin_ratio(0.0).unwrap()[0], f64::INFINITY);
    let flat = panel(vec![0.0, 0.0], PeriodKind::Daily);
    assert!(flat.calmar().unwrap()[0].is_nan());
    assert!(flat.martin_ratio(0.0).unwrap()[0].is_nan());
}

#[test]
fn burke_uses_all_episodes_with_observation_normalization() {
    // Binary-fraction losses recover exactly, with depths 50%, 75%, 87.5%.
    let perf = panel(vec![-0.5, 1.0, -0.75, 3.0, -0.875, 7.0], PeriodKind::Daily);
    close(
        perf.cagr(CagrDayCount::default(), DayCountContext::default())
            .unwrap()[0],
        0.0,
    );
    close(perf.max_drawdown().unwrap()[0], -0.875);
    close(perf.burke_ratio(0.01).unwrap()[0], -0.0194986671288573);
}

#[test]
fn fiscal_period_stats_matches_shared_boundary_groups() {
    // Decimal gross products on the independently enumerated fiscal calendar,
    // then unweighted means, extrema and counts of the completed buckets.
    #[derive(serde::Deserialize)]
    struct Reference {
        n_obs: usize,
        best: f64,
        worst: f64,
        avg_return: f64,
    }
    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        initial_date: String,
        start_month: u8,
        start_day: u8,
        dates: Vec<String>,
        returns: Vec<f64>,
        stats: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Reference>>,
    }
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../data/fiscal_buckets.json")).unwrap();
    for case in cases {
        let dates = case
            .dates
            .iter()
            .map(|s| finstack_quant_core::dates::parse_iso_date(s).unwrap())
            .collect();
        let config =
            finstack_quant_core::dates::FiscalConfig::new(case.start_month, case.start_day)
                .unwrap();
        let mut perf = Performance::new(&crate::support::returns_panel(
            finstack_quant_core::dates::parse_iso_date(&case.initial_date).unwrap(),
            dates,
            vec![case.returns.clone()],
            vec!["FUND".into()],
            None,
            PeriodKind::Daily,
        ))
        .unwrap();
        for period in ["full", "trimmed"] {
            if period == "trimmed" {
                perf.reset_date_range(
                    perf.get_dates()[1],
                    perf.get_dates()[case.returns.len() - 2],
                )
                .unwrap();
            }
            let ledger = &case.stats[period];
            assert_eq!(ledger.len(), 6, "{}", case.name);
            for (label, expected) in ledger {
                let stats = perf
                    .period_stats(0, label.parse().unwrap(), Some(config))
                    .unwrap();
                assert_eq!(stats.n_obs, expected.n_obs, "{} {label}", case.name);
                close(stats.best, expected.best);
                close(stats.worst, expected.worst);
                close(stats.avg_return, expected.avg_return);
            }
        }
    }
}

#[test]
fn aggregation_propagates_unrepresentable_boundaries() {
    let perf = Performance::new(&crate::support::returns_panel(
        Date::MAX.previous_day().unwrap().previous_day().unwrap(),
        vec![Date::MAX.previous_day().unwrap(), Date::MAX],
        vec![vec![0.01, 0.02]],
        vec!["FUND".into()],
        None,
        PeriodKind::Daily,
    ))
    .unwrap();
    for kind in [
        PeriodKind::Daily,
        PeriodKind::Weekly,
        PeriodKind::Monthly,
        PeriodKind::Quarterly,
        PeriodKind::SemiAnnual,
        PeriodKind::Annual,
    ] {
        assert!(perf.periodic_returns(kind).is_err());
        assert!(perf.period_stats(0, kind, None).is_err());
        assert!(
            perf.period_stats(
                0,
                kind,
                Some(
                    finstack_quant_core::dates::FiscalConfig::new(10, 1)
                        .expect("valid fiscal start")
                )
            )
            .is_err()
        );
    }
}

/// Three separate declines, each back at the opening price of 100. Compounding
/// the rounded returns leaves about 1e-17 of loss at each recovery.
fn recovering_prices() -> Vec<f64> {
    vec![100.0, 96.0, 100.0, 90.0, 100.0, 86.0, 100.0, 105.0]
}

fn price_panel(columns: Vec<Vec<f64>>, names: &[&str]) -> Performance {
    Performance::new(&crate::support::prices_panel(
        dates(columns[0].len()),
        columns,
        names.iter().map(|name| (*name).to_string()).collect(),
        Some(names[0]),
        PeriodKind::Daily,
    ))
    .unwrap()
}

#[test]
fn a_price_back_at_its_peak_ends_the_drawdown() {
    let mut perf = price_panel(vec![recovering_prices()], &["A"]);
    let path = [0.0, -0.1, 0.0, -0.14, 0.0, 0.0];
    assert_eq!(perf.get_drawdown_series()[0][0], -0.04);
    assert_eq!(perf.get_drawdown_series()[0][1..], path);
    let days = dates(8);
    let episodes = perf.drawdown_details(0, 9).unwrap();
    let spans: Vec<_> = episodes
        .iter()
        .map(|e| (e.start, e.valley, e.end, e.max_drawdown))
        .collect();
    assert_eq!(
        spans,
        [
            (days[4], days[5], Some(days[6]), -0.14),
            (days[2], days[3], Some(days[4]), -0.1),
            (days[0], days[1], Some(days[2]), -0.04),
        ]
    );
    assert_eq!(perf.max_drawdown_duration().unwrap(), vec![Some(2)]);

    // A selected window rebases at its own opening price and restores alike.
    perf.reset_date_range(days[2], days[7]).unwrap();
    assert_eq!(perf.get_drawdown_series()[0], path);
    let restored: Performance =
        serde_json::from_str(&serde_json::to_string(&perf).unwrap()).unwrap();
    assert_eq!(restored.get_drawdown_series()[0], path);
}

#[test]
fn paired_and_ragged_price_drawdowns_use_the_common_opening() {
    let nan = f64::NAN;
    let perf = price_panel(
        vec![
            recovering_prices(),
            vec![nan, 50.0, 48.0, 50.0, 45.0, 50.0, nan, nan],
        ],
        &["A", "B"],
    );
    assert_eq!(perf.get_drawdown_series()[1], [-0.04, 0.0, -0.1, 0.0]);
    // Common returns span the second to the sixth valuation, where A opens at 96.
    // A falls 10% and then 14% from 100; B is at 48, 50, 45 and 50 of 50.
    let difference = &perf.drawdown_difference().unwrap()[1];
    assert_eq!(difference.len(), 4);
    for (actual, expected) in difference.iter().zip([-0.04, 0.1, -0.1, 0.14]) {
        close(*actual, expected);
    }
    assert_eq!(perf.drawdown_difference().unwrap()[0], [0.0; 7]);
}

#[test]
fn restored_prices_must_reproduce_the_stored_returns() {
    let perf = price_panel(vec![recovering_prices()], &["A"]);
    let state = serde_json::to_value(&perf).unwrap();
    assert_eq!(state["prices"][0], json!(recovering_prices()));
    for (key, value) in [
        ("returns", json!([[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]])),
        ("prices", json!([[100.0, 96.0]])),
        ("prices", json!([])),
        (
            "prices",
            json!([[100.0, 96.0, 100.0, 90.0, 100.0, 86.0, 100.0, -5.0]]),
        ),
    ] {
        let mut invalid = state.clone();
        invalid[key] = value;
        assert!(
            serde_json::from_value::<Performance>(invalid).is_err(),
            "accepted {key}"
        );
    }
    // A return panel has no observed levels to store.
    let returns = serde_json::to_value(panel(vec![0.1, -0.1], PeriodKind::Daily)).unwrap();
    assert!(returns.get("prices").is_none());
}

#[test]
fn equal_returns_have_their_own_value_as_every_mean() {
    for value in [0.006, 0.012, 0.0033, -0.006] {
        for count in [3, 6, 12, 24] {
            let stats = panel(vec![value; count], PeriodKind::Daily)
                .period_stats(0, PeriodKind::Daily, None)
                .unwrap();
            assert_eq!(stats.n_obs, count);
            assert_eq!([stats.best, stats.worst, stats.avg_return], [value; 3]);
            let (used, unused) = if value > 0.0 {
                (stats.avg_win, stats.avg_loss)
            } else {
                (stats.avg_loss, stats.avg_win)
            };
            assert_eq!(used, value);
            assert!(unused.is_nan());
        }
    }
    // Equal wins beside one loss: the conditional mean is still the win.
    let stats = panel(vec![0.006, 0.006, 0.006, -0.01], PeriodKind::Daily)
        .period_stats(0, PeriodKind::Daily, None)
        .unwrap();
    assert_eq!((stats.avg_win, stats.avg_loss), (0.006, -0.01));
}

#[test]
fn rolling_series_json_rejects_values_outside_the_metric_domain() {
    let perf = panel(vec![0.01, -0.02, 0.03, 0.01], PeriodKind::Daily);
    let volatility = serde_json::to_value(perf.rolling_volatility(0, 3).unwrap()).unwrap();
    let returns = serde_json::to_value(perf.rolling_returns(0, 3).unwrap()).unwrap();
    for (state, bad) in [
        (&volatility, json!(-0.5)),
        (&volatility, json!("inf")),
        (&returns, json!(-1.5)),
        (&returns, json!("nan")),
    ] {
        assert!(
            serde_json::from_value::<finstack_quant_analytics::DatedSeries>(state.clone()).is_ok()
        );
        let mut invalid = state.clone();
        invalid["values"][0] = bad;
        let error = serde_json::from_value::<finstack_quant_analytics::DatedSeries>(invalid)
            .unwrap_err()
            .to_string();
        assert!(error.contains("outside its domain"), "{error}");
    }
}
