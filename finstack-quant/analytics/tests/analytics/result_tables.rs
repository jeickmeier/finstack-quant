//! Table contracts of the analytics result exports.

use finstack_quant_analytics::{
    BetaResult, CorrelationResult, DatedSeries, DrawdownEpisode, GreeksResult, LookbackReturns,
    MultiFactorResult, PeriodStats, RollingGreeks, RollingMetric,
};
use finstack_quant_core::Error;
use finstack_quant_core::dates::{Date, FiscalConfig};
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use time::Month;

fn d(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

fn data<'a>(table: &'a TableEnvelope, name: &str) -> &'a TableColumnData {
    &table
        .column(name)
        .unwrap_or_else(|| panic!("missing column {name}"))
        .data
}

fn f64s(values: &[f64]) -> TableColumnData {
    TableColumnData::Float64(values.to_vec())
}

fn strings(values: &[&str]) -> TableColumnData {
    TableColumnData::String(values.iter().map(|v| (*v).to_owned()).collect())
}

fn assert_validation_contains<T: std::fmt::Debug>(result: Result<T, Error>, needle: &str) {
    match result {
        Err(Error::Validation(message)) => assert!(
            message.contains(needle),
            "expected {needle:?} in {message:?}"
        ),
        other => panic!("expected validation error containing {needle:?}, got {other:?}"),
    }
}

const PERIOD_STATS_FIELDS: [&str; 15] = [
    "n_obs",
    "wins",
    "losses",
    "best",
    "worst",
    "consecutive_wins",
    "consecutive_losses",
    "win_rate",
    "avg_return",
    "avg_win",
    "avg_loss",
    "payoff_ratio",
    "profit_factor",
    "cpc_index",
    "kelly_risk_fraction",
];

fn sample_period_stats() -> PeriodStats {
    PeriodStats {
        n_obs: 12,
        wins: 7,
        losses: 4,
        best: 0.08,
        worst: -0.05,
        consecutive_wins: 3,
        consecutive_losses: 2,
        win_rate: 0.6363636363636364, // Seven wins in eleven periods.
        avg_return: 0.01,
        avg_win: 0.03,
        avg_loss: -0.02,
        payoff_ratio: 1.5,
        profit_factor: 2.625,
        cpc_index: 1.2,
        kelly_risk_fraction: 0.25,
    }
}

#[test]
fn period_stats_table_is_one_row_with_integer_counts() {
    let stats = sample_period_stats();
    let table = stats.to_table().expect("period stats table");

    assert_eq!(names(&table), PERIOD_STATS_FIELDS);
    assert_eq!(table.get_row_count(), 1);
    for (name, count) in [
        ("n_obs", 12),
        ("wins", 7),
        ("losses", 4),
        ("consecutive_wins", 3),
        ("consecutive_losses", 2),
    ] {
        assert_eq!(data(&table, name), &TableColumnData::Int64(vec![count]));
    }
    assert_eq!(data(&table, "best"), &f64s(&[0.08]));
    assert_eq!(data(&table, "worst"), &f64s(&[-0.05]));
    assert_eq!(data(&table, "win_rate"), &f64s(&[0.6363636363636364]));
    assert_eq!(data(&table, "avg_return"), &f64s(&[0.01]));
    assert_eq!(data(&table, "avg_win"), &f64s(&[0.03]));
    assert_eq!(data(&table, "avg_loss"), &f64s(&[-0.02]));
    assert_eq!(data(&table, "payoff_ratio"), &f64s(&[1.5]));
    assert_eq!(data(&table, "profit_factor"), &f64s(&[2.625]));
    assert_eq!(data(&table, "cpc_index"), &f64s(&[1.2]));
    assert_eq!(data(&table, "kelly_risk_fraction"), &f64s(&[0.25]));
}

type Overflow = (&'static str, fn(&mut PeriodStats));

#[test]
fn period_stats_table_rejects_counts_beyond_i64() {
    let overflows: [Overflow; 5] = [
        ("n_obs", |s| s.n_obs = usize::MAX),
        ("wins", |s| s.wins = usize::MAX),
        ("losses", |s| s.losses = usize::MAX),
        ("consecutive_wins", |s| s.consecutive_wins = usize::MAX),
        ("consecutive_losses", |s| s.consecutive_losses = usize::MAX),
    ];
    for (field, overflow) in overflows {
        let mut stats = sample_period_stats();
        overflow(&mut stats);
        assert_validation_contains(stats.to_table(), &format!("{field} ({})", usize::MAX));
    }
}

#[test]
fn period_stats_series_table_lists_every_metric_as_float() {
    let stats = sample_period_stats();
    let table = stats.to_series_table().expect("series table");

    assert_eq!(names(&table), ["metric", "period_stats"]);
    assert_eq!(table.get_row_count(), 15);
    assert_eq!(data(&table, "metric"), &strings(&PERIOD_STATS_FIELDS));
    assert_eq!(
        data(&table, "period_stats"),
        &f64s(&[
            12.0,
            7.0,
            4.0,
            0.08,
            -0.05,
            3.0,
            2.0,
            0.6363636363636364,
            0.01,
            0.03,
            -0.02,
            1.5,
            2.625,
            1.2,
            0.25,
        ])
    );
}

#[test]
fn beta_and_greeks_tables_are_single_row_summaries() {
    let beta = BetaResult {
        beta: 1.1,
        std_err: 0.05,
        ci_lower: 1.0,
        ci_upper: 1.2,
        n_obs: 250,
        confidence_level: 0.95,
    };
    let table = beta.to_table().expect("beta table");
    assert_eq!(
        names(&table),
        [
            "beta",
            "std_err",
            "ci_lower",
            "ci_upper",
            "n_obs",
            "confidence_level"
        ]
    );
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(data(&table, "beta"), &f64s(&[1.1]));
    assert_eq!(data(&table, "std_err"), &f64s(&[0.05]));
    assert_eq!(data(&table, "ci_lower"), &f64s(&[1.0]));
    assert_eq!(data(&table, "ci_upper"), &f64s(&[1.2]));
    assert_eq!(data(&table, "n_obs"), &TableColumnData::Int64(vec![250]));
    assert_eq!(data(&table, "confidence_level"), &f64s(&[0.95]));
    assert_validation_contains(
        BetaResult {
            n_obs: usize::MAX,
            ..beta
        }
        .to_table(),
        "n_obs (",
    );

    let greeks = GreeksResult {
        alpha: 0.02,
        beta: 0.9,
        r_squared: 0.81,
        adjusted_r_squared: 0.8,
        n_obs: 60,
    };
    let table = greeks.to_table().expect("greeks table");
    assert_eq!(
        names(&table),
        ["alpha", "beta", "r_squared", "adjusted_r_squared", "n_obs"]
    );
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(data(&table, "alpha"), &f64s(&[0.02]));
    assert_eq!(data(&table, "beta"), &f64s(&[0.9]));
    assert_eq!(data(&table, "r_squared"), &f64s(&[0.81]));
    assert_eq!(data(&table, "adjusted_r_squared"), &f64s(&[0.8]));
    assert_eq!(data(&table, "n_obs"), &TableColumnData::Int64(vec![60]));
    assert_validation_contains(
        GreeksResult {
            n_obs: usize::MAX,
            ..greeks
        }
        .to_table(),
        "n_obs (",
    );
}

#[test]
fn rolling_greeks_table_aligns_dates_with_coefficients() {
    let dates = vec![d(2024, Month::January, 31), d(2024, Month::February, 29)];
    let greeks = RollingGreeks {
        dates: dates.clone(),
        alphas: vec![0.01, f64::NAN],
        betas: vec![1.05, f64::NAN],
    };
    let table = greeks.to_table().expect("rolling greeks table");

    assert_eq!(names(&table), ["date", "alpha", "beta"]);
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(data(&table, "date"), &TableColumnData::Date(dates.clone()));
    let TableColumnData::Float64(alphas) = data(&table, "alpha") else {
        panic!("alpha must be a float column");
    };
    assert_eq!(alphas[0], 0.01);
    assert!(alphas[1].is_nan());
    let TableColumnData::Float64(betas) = data(&table, "beta") else {
        panic!("beta must be a float column");
    };
    assert_eq!(betas[0], 1.05);
    assert!(betas[1].is_nan());

    let misaligned = RollingGreeks {
        dates,
        alphas: vec![0.01],
        betas: vec![1.05],
    };
    assert_validation_contains(misaligned.to_table(), "column 'alpha' has 1 rows");
}

#[test]
fn multi_factor_table_repeats_summary_scalars_per_factor() {
    let result = MultiFactorResult {
        alpha: 0.03,
        betas: vec![0.9, -0.2, 0.4],
        r_squared: 0.7,
        adjusted_r_squared: 0.68,
        residual_vol: 0.12,
        n_obs: 120,
    };

    let default_names = result.to_table(None).expect("default factor names");
    assert_eq!(
        names(&default_names),
        [
            "factor",
            "beta",
            "alpha",
            "r_squared",
            "adjusted_r_squared",
            "residual_vol",
            "n_obs"
        ]
    );
    assert_eq!(default_names.get_row_count(), 3);
    assert_eq!(
        data(&default_names, "factor"),
        &strings(&["factor_0", "factor_1", "factor_2"])
    );
    assert_eq!(data(&default_names, "beta"), &f64s(&[0.9, -0.2, 0.4]));
    assert_eq!(data(&default_names, "alpha"), &f64s(&[0.03; 3]));
    assert_eq!(data(&default_names, "r_squared"), &f64s(&[0.7; 3]));
    assert_eq!(
        data(&default_names, "adjusted_r_squared"),
        &f64s(&[0.68; 3])
    );
    assert_eq!(data(&default_names, "residual_vol"), &f64s(&[0.12; 3]));
    assert_eq!(
        data(&default_names, "n_obs"),
        &TableColumnData::Int64(vec![120; 3])
    );

    let labels = ["MKT".to_owned(), "SMB".to_owned(), "HML".to_owned()];
    let named = result.to_table(Some(&labels)).expect("named factors");
    assert_eq!(data(&named, "factor"), &strings(&["MKT", "SMB", "HML"]));
    assert_eq!(data(&named, "beta"), data(&default_names, "beta"));

    assert_validation_contains(
        result.to_table(Some(&labels[..2])),
        "factor_names has 2 entries but the regression fitted 3 betas",
    );
    assert_validation_contains(
        MultiFactorResult {
            n_obs: usize::MAX,
            ..result.clone()
        }
        .to_table(None),
        "n_obs (",
    );

    let no_factors = MultiFactorResult {
        betas: Vec::new(),
        ..result
    }
    .to_table(None)
    .expect("zero-factor table");
    assert!(no_factors.is_empty());
    assert_eq!(no_factors.get_columns().len(), 7);
}

#[test]
fn drawdown_episode_table_keeps_open_end_null() {
    let recovered = DrawdownEpisode {
        start: d(2024, Month::January, 2),
        valley: d(2024, Month::January, 10),
        end: Some(d(2024, Month::January, 22)),
        duration_days: 20,
        max_drawdown: -0.15,
    };
    let table = recovered.to_table().expect("drawdown table");

    assert_eq!(
        names(&table),
        ["start", "valley", "end", "duration_days", "max_drawdown"]
    );
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(
        data(&table, "start"),
        &TableColumnData::Date(vec![d(2024, Month::January, 2)])
    );
    assert_eq!(
        data(&table, "valley"),
        &TableColumnData::Date(vec![d(2024, Month::January, 10)])
    );
    assert_eq!(
        data(&table, "end"),
        &TableColumnData::NullableDate(vec![Some(d(2024, Month::January, 22))])
    );
    assert_eq!(
        data(&table, "duration_days"),
        &TableColumnData::Int64(vec![20])
    );
    assert_eq!(data(&table, "max_drawdown"), &f64s(&[-0.15]));

    let open = DrawdownEpisode {
        end: None,
        ..recovered
    };
    assert_eq!(
        data(&open.to_table().expect("open episode"), "end"),
        &TableColumnData::NullableDate(vec![None])
    );
}

#[test]
fn lookback_returns_table_has_one_row_per_ticker() {
    let lookback = LookbackReturns {
        ref_date: d(2024, Month::June, 28),
        ticker_names: vec!["SPY".into(), "AGG".into()],
        mtd: vec![0.01, -0.002],
        qtd: vec![0.03, 0.004],
        ytd: vec![0.12, -0.01],
        fytd: vec![0.12, -0.01],
        fiscal_config: FiscalConfig::calendar_year(),
        mtd_samples: Vec::new(),
        qtd_samples: Vec::new(),
        ytd_samples: Vec::new(),
        fytd_samples: Vec::new(),
    };
    let table = lookback.to_table().expect("lookback table");

    assert_eq!(names(&table), ["ticker", "mtd", "qtd", "ytd", "fytd"]);
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(data(&table, "ticker"), &strings(&["SPY", "AGG"]));
    assert_eq!(data(&table, "mtd"), &f64s(&[0.01, -0.002]));
    assert_eq!(data(&table, "qtd"), &f64s(&[0.03, 0.004]));
    assert_eq!(data(&table, "ytd"), &f64s(&[0.12, -0.01]));
    assert_eq!(data(&table, "fytd"), &f64s(&[0.12, -0.01]));

    let misaligned = LookbackReturns {
        fytd: vec![0.12],
        ..lookback
    };
    assert_validation_contains(misaligned.to_table(), "column 'fytd' has 1 rows");
}

#[test]
fn dated_series_table_names_value_column_after_metric() {
    let dates = vec![d(2024, Month::March, 1), d(2024, Month::March, 4)];
    for (metric, label) in [
        (RollingMetric::Volatility, "volatility"),
        (RollingMetric::Sortino, "sortino"),
        (RollingMetric::Sharpe, "sharpe"),
        (RollingMetric::Return, "return"),
    ] {
        let series = DatedSeries {
            values: vec![0.2, 0.25],
            dates: dates.clone(),
            value_column: metric,
        };
        let table = series.to_table().expect("dated series table");
        assert_eq!(names(&table), ["date", label]);
        assert_eq!(table.get_row_count(), 2);
        assert_eq!(data(&table, "date"), &TableColumnData::Date(dates.clone()));
        assert_eq!(data(&table, label), &f64s(&[0.2, 0.25]));
    }

    let misaligned = DatedSeries {
        values: vec![0.2],
        dates,
        value_column: RollingMetric::Sharpe,
    };
    assert_validation_contains(misaligned.to_table(), "column 'sharpe' has 1 rows");
}

#[test]
fn correlation_table_is_square_with_leading_ticker_labels() {
    let result = CorrelationResult::new(
        vec!["SPY".into(), "AGG".into(), "GLD".into()],
        vec![
            vec![1.0, -0.3, 0.1],
            vec![-0.3, 1.0, 0.2],
            vec![0.1, 0.2, 1.0],
        ],
        20,
        d(2024, Month::January, 2),
        d(2024, Month::February, 28),
    )
    .expect("valid correlation result");
    let table = result.to_table().expect("correlation table");

    assert_eq!(names(&table), ["ticker", "SPY", "AGG", "GLD"]);
    assert_eq!(table.get_row_count(), 3);
    assert_eq!(data(&table, "ticker"), &strings(&["SPY", "AGG", "GLD"]));
    assert_eq!(data(&table, "SPY"), &f64s(&[1.0, -0.3, 0.1]));
    assert_eq!(data(&table, "AGG"), &f64s(&[-0.3, 1.0, 0.2]));
    assert_eq!(data(&table, "GLD"), &f64s(&[0.1, 0.2, 1.0]));

    let missing_row = CorrelationResult {
        matrix: result.matrix[..2].to_vec(),
        ..result.clone()
    };
    assert_validation_contains(
        missing_row.to_table(),
        "correlation matrix has 2 rows for 3 tickers",
    );

    let short_row = CorrelationResult {
        matrix: vec![vec![1.0, -0.3, 0.1], vec![-0.3, 1.0], vec![0.1, 0.2, 1.0]],
        ..result
    };
    assert_validation_contains(
        short_row.to_table(),
        "correlation matrix row shorter than tickers",
    );
}
