//! Deterministic fixtures shared by analytics Criterion targets.
//!
//! A seeded generator, with no RNG crate and no clock, so every run times the
//! same input.

use finstack_quant_analytics::{PanelSeriesKind, Performance, PerformancePanel};
use finstack_quant_core::dates::{Date, PeriodKind};
use time::Month;

/// Splitmix64-style iteration mapped into `(-0.02, 0.02)`.
pub fn synthetic_returns(n: usize, seed: u64) -> Vec<f64> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (0..n)
        .map(|_| {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            let u = ((z ^ (z >> 31)) as f64) / (u64::MAX as f64);
            (u - 0.5) * 0.04
        })
        .collect()
}

/// Consecutive calendar days from 2020-01-01.
pub fn synthetic_dates(n: usize) -> Vec<Date> {
    let start = Date::from_calendar_date(2020, Month::January, 1).expect("valid");
    let mut dates = Vec::with_capacity(n);
    let mut d = start;
    for _ in 0..n {
        dates.push(d);
        d = d.next_day().expect("next day");
    }
    dates
}

/// Single-ticker daily `Performance` from synthetic returns.
pub fn perf_from_returns(n: usize, seed: u64) -> Performance {
    let returns = synthetic_returns(n, seed);
    let dates = synthetic_dates(n + 1);
    Performance::new(&returns_panel(
        dates,
        vec![returns],
        vec!["X".to_string()],
        None,
        PeriodKind::Daily,
    ))
    .expect("performance from returns")
}

/// Multi-ticker panel. Column 0 is the benchmark.
pub fn perf_panel(n_obs: usize, n_tickers: usize, seed: u64) -> Performance {
    assert!(n_tickers >= 2, "panel must have at least benchmark + 1");
    let dates = synthetic_dates(n_obs + 1);
    let mut columns: Vec<Vec<f64>> = Vec::with_capacity(n_tickers);
    let mut names: Vec<String> = Vec::with_capacity(n_tickers);
    for i in 0..n_tickers {
        columns.push(synthetic_returns(n_obs, seed.wrapping_add(i as u64)));
        names.push(format!("T{i}"));
    }
    Performance::new(&returns_panel(
        dates,
        columns,
        names,
        Some("T0"),
        PeriodKind::Daily,
    ))
    .expect("performance panel")
}

/// A price panel from the five values a benchmark supplies.
pub fn prices_panel(
    dates: Vec<Date>,
    series: Vec<Vec<f64>>,
    ticker_names: Vec<String>,
    benchmark_ticker: Option<&str>,
    frequency: PeriodKind,
) -> PerformancePanel {
    PerformancePanel {
        dates,
        series,
        kind: PanelSeriesKind::Prices,
        ticker_names,
        benchmark_ticker: benchmark_ticker.map(str::to_owned),
        frequency: Some(frequency),
    }
}

/// A simple-return panel from the five values a benchmark supplies.
pub fn returns_panel(
    dates: Vec<Date>,
    series: Vec<Vec<f64>>,
    ticker_names: Vec<String>,
    benchmark_ticker: Option<&str>,
    frequency: PeriodKind,
) -> PerformancePanel {
    PerformancePanel {
        kind: PanelSeriesKind::Returns,
        ..prices_panel(dates, series, ticker_names, benchmark_ticker, frequency)
    }
}
