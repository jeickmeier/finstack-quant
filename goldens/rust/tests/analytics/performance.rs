//! Ten years of daily returns for ten funds against exact rational arithmetic.

use finstack_quant_analytics::{Performance, PerformancePanel, max_drawdown};
use finstack_quant_core::dates::PeriodKind;
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    panel: PerformancePanel,
    correlation: Vec<Vec<f64>>,
    regression: Regression,
    drawdown: Vec<f64>,
    max_drawdown: f64,
    monthly: Monthly,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Regression {
    n_obs: usize,
    alpha: f64,
    betas: Vec<f64>,
    r_squared: f64,
    adjusted_r_squared: f64,
    residual_vol: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Monthly {
    n_obs: usize,
    wins: usize,
    losses: usize,
    consecutive_wins: usize,
    consecutive_losses: usize,
    best: f64,
    worst: f64,
    win_rate: f64,
    avg_return: f64,
    avg_win: f64,
    avg_loss: f64,
    payoff_ratio: f64,
    profit_factor: f64,
    cpc_index: f64,
    kelly_risk_fraction: f64,
}

fn load() -> (Case, f64) {
    let mut suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("analytics/performance.json")).expect("golden suite");
    assert_eq!(suite.cases.len(), 1);
    let bound = suite.meta.extra["tolerance"]["absolute"]
        .as_f64()
        .expect("recorded tolerance");
    (suite.cases.remove(0), bound)
}

fn assert_close(actual: &[f64], expected: &[f64], bound: f64, label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}");
    for (i, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (actual - expected).abs() <= bound,
            "{label} {i}: got {actual}, expected {expected} within {bound}"
        );
    }
}

#[test]
fn a_ten_fund_correlation_matrix_matches_exact_products() {
    let (case, bound) = load();
    let result = Performance::new(&case.panel)
        .expect("panel")
        .correlation_matrix()
        .expect("correlation");
    assert_eq!(result.n_obs, case.panel.series[0].len(), "{}", case.id);
    assert_eq!(result.tickers, case.panel.ticker_names);
    assert_eq!(result.matrix.len(), case.correlation.len());
    for (fund, (actual, expected)) in result.matrix.iter().zip(&case.correlation).enumerate() {
        assert_close(actual, expected, bound, &format!("fund {fund} with fund"));
    }
}

#[test]
fn a_three_factor_regression_matches_the_exact_normal_equations() {
    let (case, bound) = load();
    let last = case.panel.series.len() - 1;
    let factors: Vec<&[f64]> = case.panel.series[..3].iter().map(Vec::as_slice).collect();
    let result = Performance::new(&case.panel)
        .expect("panel")
        .multi_factor_greeks(last, &factors, 0.0)
        .expect("regression");
    let expected = &case.regression;
    assert_eq!(result.n_obs, expected.n_obs);
    assert_close(&result.betas, &expected.betas, bound, "beta");
    assert_close(
        &[
            result.alpha,
            result.r_squared,
            result.adjusted_r_squared,
            result.residual_vol,
        ],
        &[
            expected.alpha,
            expected.r_squared,
            expected.adjusted_r_squared,
            expected.residual_vol,
        ],
        bound,
        "alpha, R squared, adjusted R squared, residual volatility",
    );
}

#[test]
fn a_ten_year_drawdown_path_matches_its_decimal_wealth() {
    let (case, bound) = load();
    let performance = Performance::new(&case.panel).expect("panel");
    assert_close(
        &performance.get_drawdown_series()[0],
        &case.drawdown,
        bound,
        "drawdown on day",
    );
    let by_series = performance.max_drawdown().expect("maximum drawdown");
    let lowest = max_drawdown(&case.panel.series[0]).expect("maximum drawdown");
    assert_close(
        &[by_series[0], lowest],
        &[case.max_drawdown; 2],
        bound,
        "maximum drawdown",
    );
}

#[test]
fn monthly_win_and_loss_statistics_match_compounded_months() {
    let (case, bound) = load();
    let actual = Performance::new(&case.panel)
        .expect("panel")
        .period_stats(0, PeriodKind::Monthly, None)
        .expect("period statistics");
    let expected = &case.monthly;
    assert_eq!(
        [
            actual.n_obs,
            actual.wins,
            actual.losses,
            actual.consecutive_wins,
            actual.consecutive_losses,
        ],
        [
            expected.n_obs,
            expected.wins,
            expected.losses,
            expected.consecutive_wins,
            expected.consecutive_losses,
        ]
    );
    assert_close(
        &[
            actual.best,
            actual.worst,
            actual.win_rate,
            actual.avg_return,
            actual.avg_win,
            actual.avg_loss,
            actual.payoff_ratio,
            actual.profit_factor,
            actual.cpc_index,
            actual.kelly_risk_fraction,
        ],
        &[
            expected.best,
            expected.worst,
            expected.win_rate,
            expected.avg_return,
            expected.avg_win,
            expected.avg_loss,
            expected.payoff_ratio,
            expected.profit_factor,
            expected.cpc_index,
            expected.kelly_risk_fraction,
        ],
        bound,
        "monthly statistic",
    );
}
