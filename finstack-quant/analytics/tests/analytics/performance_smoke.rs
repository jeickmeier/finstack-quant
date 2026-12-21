//! Exercise the `Performance` facade to improve coverage of `performance.rs`.
//!
//! This is intentionally a broad API smoke test: it wires realistic inputs and
//! invokes most public methods with valid parameters.

use finstack_quant_analytics::Performance;
use finstack_quant_core::ErrorKind;
use finstack_quant_core::dates::{Date, DayCountContext, FiscalConfig, PeriodKind};
use finstack_quant_test_utils::assert::matches_risk;
use time::Month;

fn calendar_days(start: Date, n: usize) -> Vec<Date> {
    let mut out = Vec::with_capacity(n);
    let mut d = start;
    for _ in 0..n {
        out.push(d);
        d = d.next_day().expect("finite calendar");
    }
    out
}

fn ramp(len: usize, start: f64, step: f64) -> Vec<f64> {
    (0..len).map(|i| start + step * i as f64).collect()
}

// Controls prepared independently from the two fixed price histories using
// NumPy sample moments, linear quantiles, fractional empirical tail weights,
// price-to-peak drawdowns and intercept OLS. Use 252 sessions, Act/365 for
// CAGR and 2% effective cash where requested. Absolute tolerance allows for
// binary64 reductions, annualization and inversion of distribution functions.
fn check(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-10, "{actual} vs {expected}");
}

fn assert_finite_panel(label: &str, panel: &[Vec<f64>], expected_lens: &[usize]) {
    assert_eq!(panel.len(), expected_lens.len(), "{label} column count");
    for (column, &expected_len) in panel.iter().zip(expected_lens) {
        assert_eq!(column.len(), expected_len, "{label} row count");
        assert!(
            column.iter().all(|value| value.is_finite()),
            "{label} should contain finite values"
        );
    }
}

#[test]
fn performance_facade_exercises_broad_api_surface() {
    let dates = calendar_days(
        Date::from_calendar_date(2025, Month::January, 1).expect("d0"),
        140,
    );
    let prices: Vec<Vec<f64>> =
        serde_json::from_str(include_str!("../data/performance_prices.json")).unwrap();
    let references: std::collections::BTreeMap<String, [f64; 2]> =
        serde_json::from_str(include_str!("../data/performance_metrics.json")).unwrap();
    let check_pair = |label: &str, values: &[f64]| {
        assert_eq!(values.len(), 2, "{label}");
        for (&value, expected) in values.iter().zip(references[label]) {
            if matches!(label, "sharpe" | "volatility") {
                assert!(
                    matches_risk(value, expected),
                    "{label}: {value} vs {expected}"
                );
            }
            assert!(
                (value - expected).abs() < 1e-10,
                "{label}: {value} vs {expected}"
            );
        }
    };

    let mut perf = Performance::new(&crate::support::prices_panel(
        dates.clone(),
        prices,
        vec!["AAA".to_string(), "BBB".to_string()],
        Some("BBB"),
        PeriodKind::Daily,
    ))
    .expect("perf");

    assert_eq!(perf.get_benchmark_idx(), Some(1));
    assert_eq!(perf.get_frequency(), Some(PeriodKind::Daily));
    let ticker_count = perf.get_ticker_names().len();
    let active_lens: Vec<usize> = (0..ticker_count)
        .map(|idx| {
            perf.get_active_dates_for_ticker(idx)
                .expect("valid ticker index")
                .len()
        })
        .collect();
    assert_eq!(active_lens, [139, 139]);
    for (label, values) in [
        (
            "cagr",
            perf.cagr(
                finstack_quant_analytics::CagrDayCount::default(),
                DayCountContext::default(),
            )
            .expect("valid performance CAGR"),
        ),
        ("annual mean", perf.mean_return(true).unwrap()),
        ("period mean", perf.mean_return(false).unwrap()),
        ("volatility", perf.volatility(true).unwrap()),
        ("sharpe", perf.sharpe(0.02).unwrap()),
        ("sortino", perf.sortino(0.0).unwrap()),
        ("calmar", perf.calmar().expect("valid Calmar ratios")),
        ("max drawdown", perf.max_drawdown().unwrap()),
        (
            "value at risk",
            perf.value_at_risk(0.95).expect("valid confidence"),
        ),
        (
            "expected shortfall",
            perf.expected_shortfall(0.95).expect("valid confidence"),
        ),
        (
            "tail ratio",
            perf.tail_ratio(0.95).expect("valid confidence"),
        ),
        ("ulcer index", perf.ulcer_index().unwrap()),
        ("skewness", perf.skewness().unwrap()),
        ("kurtosis", perf.kurtosis().unwrap()),
        ("geometric mean", perf.geometric_mean().unwrap()),
        ("downside deviation", perf.downside_deviation(0.0).unwrap()),
        ("up capture", perf.up_capture().unwrap()),
        ("down capture", perf.down_capture().unwrap()),
        ("capture ratio", perf.capture_ratio().unwrap()),
        ("omega ratio", perf.omega_ratio(0.0).unwrap()),
        ("treynor", perf.treynor(0.02).unwrap()),
        ("gain to pain", perf.gain_to_pain().unwrap()),
        (
            "martin ratio",
            perf.martin_ratio(0.0).expect("valid Martin ratios"),
        ),
        (
            "parametric var",
            perf.parametric_var(0.95, None).expect("valid confidence"),
        ),
        ("recovery factor", perf.recovery_factor().unwrap()),
        (
            "sterling ratio",
            perf.sterling_ratio(0.02, 3).expect("valid Sterling ratios"),
        ),
        (
            "burke ratio",
            perf.burke_ratio(0.02).expect("valid Burke ratios"),
        ),
        ("pain index", perf.pain_index().unwrap()),
        (
            "pain ratio",
            perf.pain_ratio(0.02).expect("valid Pain ratios"),
        ),
        (
            "conditional drawdown at risk",
            perf.cdar(0.95).expect("valid confidence"),
        ),
        ("tracking error", perf.tracking_error().unwrap()),
        ("r squared", perf.r_squared().unwrap()),
        ("batting average", perf.batting_average().unwrap()),
        ("m squared", perf.m_squared(0.02).unwrap()),
    ] {
        check_pair(label, &values);
    }

    let information_ratio = perf.information_ratio().unwrap();
    check(information_ratio[0], -0.6456606916690291);
    assert!(information_ratio[1].is_nan()); // The benchmark has zero active reward and risk.

    // Both reference excess kurtoses are negative (-1.0437 and -1.0123 in
    // performance_metrics.json), so each CF cubic coefficient 9K - 12S^2 is
    // negative: every series has an unordered CF curve and no CF quantile, so
    // CF VaR and the modified Sharpe built on it are missing for each series.
    let cf_var = perf.cornish_fisher_var(0.95, None).expect("panel CF VaR");
    assert!(cf_var.iter().all(|value| value.is_nan()));
    let modified = perf
        .modified_sharpe(0.02, 0.95)
        .expect("panel modified Sharpe");
    assert!(modified.iter().all(|value| value.is_nan()));

    let durations = perf.max_drawdown_duration().unwrap();
    assert_eq!(durations, [Some(74), Some(43)]);

    let rolling_volatility = perf.rolling_volatility(0, 20).expect("rolling volatility");
    assert_eq!(rolling_volatility.values.len(), active_lens[0] - 20 + 1);
    assert_eq!(
        rolling_volatility.dates.len(),
        rolling_volatility.values.len()
    );
    assert!(
        rolling_volatility
            .values
            .iter()
            .all(|value| value.is_finite())
    );
    assert_eq!(rolling_volatility.dates, dates[20..]);
    assert!(matches_risk(
        rolling_volatility.values[0],
        0.16914650555582142
    ));
    assert!(matches_risk(
        rolling_volatility.values.last().copied().unwrap(),
        0.12478930767612831,
    ));
    let rolling_sortino = perf.rolling_sortino(0, 25, 0.0).expect("rolling sortino");
    assert_eq!(rolling_sortino.values.len(), active_lens[0] - 25 + 1);
    assert_eq!(rolling_sortino.dates.len(), rolling_sortino.values.len());
    assert!(rolling_sortino.values.iter().all(|value| value.is_finite()));
    assert_eq!(rolling_sortino.dates, dates[25..]);
    check(rolling_sortino.values[0], 1.8067342524975964);
    check(
        rolling_sortino.values.last().copied().unwrap(),
        -8.034082432609761,
    );
    let bench_series = perf
        .get_returns_for_ticker(perf.get_benchmark_idx().unwrap())
        .expect("benchmark returns");
    let multi_factor = perf
        .multi_factor_greeks(0, &[&bench_series], 0.0)
        .expect("multi-factor regression");
    assert_eq!(multi_factor.betas.len(), 1);
    check(multi_factor.alpha, -0.006961082462597819);
    check(multi_factor.betas[0], 0.3087686789321632);
    check(multi_factor.r_squared, 0.09181767649024683);
    check(multi_factor.adjusted_r_squared, 0.08518860843543119);
    check(multi_factor.residual_vol, 0.14678599245698062);

    let cumulative = perf.cumulative_returns().unwrap();
    assert_finite_panel("cumulative returns", &cumulative, &active_lens);
    let drawdowns = perf.get_drawdown_series();
    assert_finite_panel("drawdown series", &drawdowns, &active_lens);
    assert!(
        drawdowns
            .iter()
            .flatten()
            .all(|value| (-1.0..=0.0).contains(value))
    );
    check(cumulative[0][0], 0.011096820537270569);
    check(cumulative[0][69], 0.05635184032753093);
    check(cumulative[0][138], 0.01669632346385863);
    check(cumulative[1][0], 0.014843880497454665);
    check(cumulative[1][69], 0.01607675247795859);
    check(cumulative[1][138], 0.08405155372323314);
    check(drawdowns[0][0], 0.0);
    check(drawdowns[0][69], -0.03574701902525246);
    check(drawdowns[0][138], -0.09821709820591273);
    check(drawdowns[1][0], 0.0);
    check(drawdowns[1][69], -0.09205312717752423);
    check(drawdowns[1][138], -0.06180876172549399);
    let drawdown_episodes = perf.drawdown_details(0, 3).expect("drawdown details");
    assert_eq!(drawdown_episodes.len(), 3);
    assert_eq!(drawdown_episodes[0].start, dates[7]);
    assert_eq!(drawdown_episodes[0].valley, dates[30]);
    assert_eq!(drawdown_episodes[0].end, Some(dates[81]));
    check(drawdown_episodes[0].max_drawdown, -0.10924914183613954);
    assert_eq!(drawdown_episodes[1].start, dates[115]);
    assert_eq!(drawdown_episodes[1].valley, dates[137]);
    assert_eq!(drawdown_episodes[1].end, None);
    check(drawdown_episodes[1].max_drawdown, -0.10368466155301714);
    assert_eq!(drawdown_episodes[2].start, dates[84]);
    assert_eq!(drawdown_episodes[2].valley, dates[106]);
    assert_eq!(drawdown_episodes[2].end, Some(dates[115]));
    check(drawdown_episodes[2].max_drawdown, -0.10217319074537301);

    let betas = perf.beta().unwrap();
    assert_eq!(betas.len(), ticker_count);
    check(betas[0].beta, 0.3087686789321632);
    check(betas[0].std_err, 0.08296526968270228);
    check(betas[0].ci_lower, 0.14471056512402333);
    check(betas[0].ci_upper, 0.47282679274030304);
    check(betas[1].beta, 1.0);
    check(betas[1].std_err, 0.0);
    check(betas[1].ci_lower, 1.0);
    check(betas[1].ci_upper, 1.0);

    let greeks = perf.greeks(0.0).unwrap();
    assert_eq!(greeks.len(), ticker_count);
    check(greeks[0].alpha, -0.006961082462597819);
    check(greeks[0].beta, 0.3087686789321632);
    check(greeks[0].r_squared, 0.09181767649024683);
    check(greeks[0].adjusted_r_squared, 0.08518860843543119);
    check(greeks[1].alpha, 0.0);
    check(greeks[1].beta, 1.0);
    check(greeks[1].r_squared, 1.0);
    check(greeks[1].adjusted_r_squared, 1.0);

    let rolling_greeks = perf.rolling_greeks(0, 30, 0.0).expect("rolling greeks");
    let rolling_count = active_lens[0] - 30 + 1;
    assert_eq!(rolling_greeks.dates.len(), rolling_count);
    assert_eq!(rolling_greeks.alphas.len(), rolling_count);
    assert_eq!(rolling_greeks.betas.len(), rolling_count);
    assert!(rolling_greeks.alphas.iter().all(|value| value.is_finite()));
    assert!(rolling_greeks.betas.iter().all(|value| value.is_finite()));
    assert_eq!(rolling_greeks.dates, dates[30..]);
    check(rolling_greeks.alphas[0], -0.23675037055121845);
    check(rolling_greeks.betas[0], 0.38123754141163624);
    check(rolling_greeks.alphas[109], -0.24449247770324012);
    check(rolling_greeks.betas[109], 0.34277210041705647);
    let rolling_sharpe = perf.rolling_sharpe(0, 30, 0.02).expect("rolling sharpe");
    assert_eq!(rolling_sharpe.values.len(), rolling_count);
    assert_eq!(rolling_sharpe.dates.len(), rolling_count);
    assert!(rolling_sharpe.values.iter().all(|value| value.is_finite()));
    assert_eq!(rolling_sharpe.dates, dates[30..]);
    assert!(matches_risk(rolling_sharpe.values[0], -1.3501437980507789));
    assert!(matches_risk(
        rolling_sharpe.values.last().copied().unwrap(),
        -1.1846303074493394,
    ));
    let ref_date = *perf.get_active_dates().last().expect("last active date");
    let lookbacks = perf
        .lookback_returns(
            Some(ref_date),
            Some(FiscalConfig::new(10, 1).expect("valid fiscal start")),
        )
        .expect("lookback");
    check_pair("month-to-date lookback", &lookbacks.mtd);
    check_pair("quarter-to-date lookback", &lookbacks.qtd);
    check_pair("year-to-date lookback", &lookbacks.ytd);
    check_pair("fiscal-year-to-date lookback", &lookbacks.fytd);

    let period_stats = perf
        .period_stats(0, PeriodKind::Monthly, None)
        .expect("period stats");
    check(period_stats.best, 0.042368450214663456);
    check(period_stats.worst, -0.07467882039329478);
    check(period_stats.avg_return, 0.0044353706528730994);
    check(period_stats.win_rate, 0.6);

    let correlation = perf.correlation_matrix().expect("psd correlation").matrix;
    assert_eq!(correlation.len(), ticker_count);
    for (i, row) in correlation.iter().enumerate() {
        assert_eq!(row.len(), ticker_count);
        assert!((row[i] - 1.0).abs() < 1e-12);
        for (j, value) in row.iter().enumerate() {
            assert!(value.is_finite());
            assert!((value - correlation[j][i]).abs() < 1e-12);
        }
    }
    check(correlation[0][1], 0.303014317302412);
    let outperformance = perf.cumulative_returns_outperformance().unwrap();
    assert_finite_panel("cumulative outperformance", &outperformance, &active_lens);
    let drawdown_difference = perf.drawdown_difference().unwrap();
    assert_finite_panel("drawdown difference", &drawdown_difference, &active_lens);
    check(outperformance[0][0], -0.0036922526037673764);
    check(outperformance[0][69], 0.03963784010543625);
    check(outperformance[0][138], -0.06213286630883874);
    check(outperformance[1][0], 0.0);
    check(outperformance[1][69], 0.0);
    check(outperformance[1][138], 0.0);
    check(drawdown_difference[0][0], 0.0);
    check(drawdown_difference[0][69], 0.05630610815227177);
    check(drawdown_difference[0][138], -0.036408336480418746);
    check(drawdown_difference[1][0], 0.0);
    check(drawdown_difference[1][69], 0.0);
    check(drawdown_difference[1][138], 0.0);
    let benchmark_drawdowns = perf
        .drawdown_details(perf.get_benchmark_idx().unwrap(), 2)
        .expect("benchmark drawdown details");
    assert_eq!(benchmark_drawdowns.len(), 2);
    assert_eq!(benchmark_drawdowns[0].start, dates[51]);
    assert_eq!(benchmark_drawdowns[0].valley, dates[73]);
    assert_eq!(benchmark_drawdowns[0].end, Some(dates[94]));
    check(benchmark_drawdowns[0].max_drawdown, -0.10910964338452034);
    assert_eq!(benchmark_drawdowns[1].start, dates[95]);
    assert_eq!(benchmark_drawdowns[1].valley, dates[104]);
    assert_eq!(benchmark_drawdowns[1].end, Some(dates[124]));
    check(benchmark_drawdowns[1].max_drawdown, -0.09736885311280297);

    let rf = vec![0.0; perf.get_active_dates().len()];
    let excess = perf.excess_returns(&rf).expect("aligned zero rf");
    assert_finite_panel("excess returns", &excess, &active_lens);
    check(excess[0][0], 0.01109682053727056);
    check(excess[0][69], 0.0001612911859596105);
    check(excess[0][138], 0.005933748611292642);
    check(excess[1][0], 0.01484388049745462);
    check(excess[1][69], -0.013768408633745413);
    check(excess[1][138], 0.006567105037904219);
    let d = perf.get_dates().to_vec();
    let baseline_cumulative = perf.cumulative_returns().unwrap();
    perf.reset_date_range(d[15], d[d.len() - 1]).unwrap();
    let windowed_cumulative = perf.cumulative_returns().unwrap();
    check(windowed_cumulative[0][123], -0.0019881413129420045);
    check(windowed_cumulative[1][123], 0.011725112340406518);
    assert!(
        windowed_cumulative
            .iter()
            .all(|column| column.len() < active_lens[0])
    );
    perf.reset_date_range(d[0], d[d.len() - 1]).unwrap();
    assert_eq!(perf.cumulative_returns().unwrap(), baseline_cumulative);

    let baseline_tracking_error = perf.tracking_error().unwrap();
    perf.reset_bench_ticker("AAA").expect("bench switch");
    assert_eq!(perf.get_benchmark_idx(), Some(0));
    check_pair("tracking error", &baseline_tracking_error);
    let switched = perf.tracking_error().unwrap();
    check(switched[0], 0.0);
    check(switched[1], 0.17952123902785938);
    perf.reset_bench_ticker("BBB").expect("restore bench");
    assert_eq!(perf.get_benchmark_idx(), Some(1));
    assert_eq!(perf.tracking_error().unwrap(), baseline_tracking_error);

    let missing = Performance::new(&crate::support::prices_panel(
        dates.clone(),
        vec![ramp(dates.len(), 1.0, 0.01)],
        vec!["X".to_string()],
        Some("missing"),
        PeriodKind::Daily,
    ));
    assert_eq!(missing.err().map(|e| e.kind()), Some(ErrorKind::NotFound));
    let unknown = perf.reset_bench_ticker("missing");
    assert_eq!(unknown.err().map(|e| e.kind()), Some(ErrorKind::NotFound));
    assert_eq!(perf.get_benchmark_idx(), Some(1));
}

#[test]
fn performance_lookback_returns_retains_empty_pre_start_reference_date() {
    let dates = calendar_days(
        Date::from_calendar_date(2025, Month::June, 1).expect("d0"),
        40,
    );
    let prices = vec![ramp(dates.len(), 50.0, 0.1)];
    let perf = Performance::new(&crate::support::prices_panel(
        dates,
        prices,
        vec!["P".to_string()],
        None,
        PeriodKind::Daily,
    ))
    .expect("performance");

    let ref_date = Date::from_calendar_date(2025, Month::May, 15).expect("ref date");
    let lookbacks = perf
        .lookback_returns(
            Some(ref_date),
            Some(FiscalConfig::new(10, 1).expect("valid fiscal start")),
        )
        .expect("lookback");
    assert!(lookbacks.mtd[0].is_nan());
    assert_eq!(lookbacks.mtd_samples[0].n_obs, 0);
    assert!(lookbacks.qtd[0].is_nan());
    assert_eq!(lookbacks.qtd_samples[0].n_obs, 0);
    assert!(lookbacks.ytd[0].is_nan());
    assert_eq!(lookbacks.ytd_samples[0].n_obs, 0);
    assert!(lookbacks.fytd[0].is_nan());
    assert_eq!(lookbacks.fytd_samples[0].n_obs, 0);
}

#[test]
fn performance_smoke_asserts_fiscal_lookback_and_zero_variance_invariants() {
    let dates = calendar_days(
        Date::from_calendar_date(2025, Month::January, 1).expect("d0"),
        40,
    );
    let flat_perf = Performance::new(&crate::support::prices_panel(
        dates.clone(),
        vec![vec![100.0; dates.len()]],
        vec!["FLAT".to_string()],
        None,
        PeriodKind::Daily,
    ))
    .expect("flat performance");

    assert!(flat_perf.sharpe(0.0).unwrap()[0].is_nan());
    assert_eq!(flat_perf.max_drawdown().unwrap(), vec![0.0]);
    assert!(
        flat_perf
            .drawdown_details(0, 3)
            .expect("drawdown details on flat series")
            .is_empty()
    );

    let rising_perf = Performance::new(&crate::support::prices_panel(
        dates,
        vec![ramp(40, 100.0, 1.0)],
        vec!["RISING".to_string()],
        None,
        PeriodKind::Daily,
    ))
    .expect("rising performance");
    let config = FiscalConfig::new(1, 15).expect("valid fiscal config");
    let ref_date = *rising_perf
        .get_active_dates()
        .last()
        .expect("last active date");
    let lookbacks = rising_perf
        .lookback_returns(Some(ref_date), Some(config))
        .expect("lookback");
    // Fiscal opening uses the January 14 close of 113 and February 9 close of 139.
    check(lookbacks.fytd[0], 0.23008849557522124);
    assert_eq!(lookbacks.fytd_samples[0].n_obs, 26);
}

#[test]
fn returns_accessors_reproduce_cumulative_returns_and_zero_rf_excess_returns() {
    let dates = calendar_days(
        Date::from_calendar_date(2025, Month::January, 1).expect("d0"),
        60,
    );
    let perf = Performance::new(&crate::support::prices_panel(
        dates.clone(),
        vec![
            ramp(dates.len(), 100.0, 0.35),
            ramp(dates.len(), 80.0, -0.1),
        ],
        vec!["AAA".to_string(), "BBB".to_string()],
        Some("BBB"),
        PeriodKind::Daily,
    ))
    .expect("perf");

    let panel = perf.get_returns();
    assert_eq!(panel.len(), perf.get_ticker_names().len());

    // The panel accessor and the checked per-ticker accessor agree.
    for (idx, series) in panel.iter().enumerate() {
        let single = perf
            .get_returns_for_ticker(idx)
            .expect("valid ticker index");
        assert_eq!(&single, series);
        // Span-aware: one return per active date for this ticker.
        assert_eq!(
            series.len(),
            perf.get_active_dates_for_ticker(idx)
                .expect("valid ticker index")
                .len()
        );
    }

    // Exact decimal adjacent and opening price ratios for the two ramps.
    let expected: Vec<[[f64; 2]; 2]> =
        serde_json::from_str(include_str!("../data/accessor_returns.json")).unwrap();
    assert_eq!(expected.len(), 59);
    let cumulative = perf.cumulative_returns().unwrap();
    let excess = perf.excess_returns(&[0.0; 59]).unwrap();
    for series in [&panel, &cumulative, &excess] {
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].len(), 59);
        assert_eq!(series[1].len(), 59);
    }
    for (day, row) in expected.iter().enumerate() {
        for (idx, &[daily, total]) in row.iter().enumerate() {
            assert!((panel[idx][day] - daily).abs() < 1e-15);
            assert!((excess[idx][day] - daily).abs() < 1e-15);
            assert!((cumulative[idx][day] - total).abs() < 1e-12);
        }
    }

    // Out-of-range indices are rejected rather than silently returning empty.
    assert!(
        perf.get_returns_for_ticker(perf.get_ticker_names().len())
            .is_err()
    );
}

#[test]
fn lookback_returns_includes_maximum_reference_date_without_overflow() {
    let last = Date::MAX;
    let mid = last.previous_day().expect("prior date");
    let first = mid.previous_day().expect("prior date");
    let perf = Performance::new(&crate::support::prices_panel(
        vec![first, mid, last],
        vec![vec![100.0, 110.0, 121.0]],
        vec!["A".into()],
        None,
        PeriodKind::Daily,
    ))
    .expect("maximum-date panel");
    for fiscal_config in [
        FiscalConfig::calendar_year(),
        FiscalConfig::new(10, 1).expect("valid fiscal start"),
    ] {
        let lookbacks = perf
            .lookback_returns(Some(Date::MAX), Some(fiscal_config))
            .expect("lookback");
        for values in [lookbacks.mtd, lookbacks.qtd, lookbacks.ytd, lookbacks.fytd] {
            assert_eq!(values.len(), 1);
            assert!((values[0] - 0.21).abs() < 1.0e-14);
        }
    }
}
