//! wasm-bindgen-test suite for `api::analytics`.
//!
//! Covers the `Performance` panel facade — the entire WASM analytics surface
//! after the Performance-only consolidation.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::analytics::JsPerformance;
use finstack_quant_wasm::api::core::dates::JsDayCountContext;
use js_sys::{Array, Float64Array, Reflect};
use serde::Deserialize;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;

const API_INVARIANTS_FIXTURE: &str =
    include_str!("../../../finstack-quant/analytics/tests/data/api_invariants_data.json");

#[derive(Deserialize)]
struct AnalyticsFixture {
    returns: Vec<f64>,
    benchmark: Vec<f64>,
    factors: Vec<Vec<f64>>,
    dates: Vec<String>,
}

fn fixture() -> AnalyticsFixture {
    serde_json::from_str(API_INVARIANTS_FIXTURE).unwrap()
}

/// Inputs include the opening valuation and explicit nulls for gaps.
fn return_panel<T: serde::Serialize>(
    dates: &[String],
    series: &[Vec<T>],
    names: &[String],
    benchmark: &str,
    frequency: &str,
) -> JsValue {
    let panel = serde_json::json!({
        "dates": dates,
        "series": series,
        "kind": "returns",
        "ticker_names": names,
        "benchmark_ticker": benchmark,
        "frequency": frequency,
    });
    JsValue::from_str(&panel.to_string())
}

fn to_f64_matrix(rows: &[Vec<f64>]) -> JsValue {
    let array = Array::new_with_length(rows.len() as u32);
    for (i, row) in rows.iter().enumerate() {
        let row_value: JsValue = Float64Array::from(row.as_slice()).into();
        array.set(i as u32, row_value);
    }
    array.into()
}

/// Deserialize a binding return that is now a `Float64Array` into a `Vec<f64>`.
fn typed_vec(value: JsValue) -> Vec<f64> {
    value
        .dyn_into::<Float64Array>()
        .expect("expected Float64Array")
        .to_vec()
}

/// Deserialize a binding return that is now `Array<Float64Array>` into a `Vec<Vec<f64>>`.
fn typed_matrix(value: JsValue) -> Vec<Vec<f64>> {
    let outer = value.dyn_into::<Array>().expect("expected outer Array");
    let mut rows = Vec::with_capacity(outer.length() as usize);
    for i in 0..outer.length() {
        rows.push(typed_vec(outer.get(i)));
    }
    rows
}

/// Read a key from a plain JS object and convert to f64 array.
fn obj_typed_vec(obj: &JsValue, key: &str) -> Vec<f64> {
    typed_vec(Reflect::get(obj, &JsValue::from_str(key)).expect("missing field"))
}

/// Build a two-ticker Performance ("TARGET", "BENCH") from the fixture's
/// return + benchmark series, with BENCH as the benchmark for greeks etc.
fn build_perf() -> JsPerformance {
    let fx = fixture();
    // returns matrix is column-major in the binding: returns[i] is the column
    // for ticker i. Two columns => target series, benchmark series.
    let returns = vec![fx.returns.clone(), fx.benchmark.clone()];
    let names = vec!["TARGET".to_string(), "BENCH".to_string()];
    let mut dates = vec!["2024-12-31".to_string()];
    dates.extend(fx.dates);
    JsPerformance::new(return_panel(&dates, &returns, &names, "BENCH", "daily")).unwrap()
}

// ---- Construction ----

#[wasm_bindgen_test]
fn from_returns_exposes_ticker_specific_active_dates() {
    let dates = vec![
        "2024-12-31".to_string(),
        "2025-01-01".to_string(),
        "2025-01-02".to_string(),
        "2025-01-03".to_string(),
        "2025-01-04".to_string(),
    ];
    let returns = vec![
        vec![Some(0.01), Some(0.02), Some(0.03), Some(0.04)],
        vec![None, Some(0.04), Some(0.06), None],
    ];
    let names = vec!["BENCH".to_string(), "PORT".to_string()];
    let perf =
        JsPerformance::new(return_panel(&dates, &returns, &names, "BENCH", "daily")).unwrap();

    assert_eq!(
        perf.get_active_dates_for_ticker(JsValue::from(1.0))
            .unwrap(),
        vec!["2025-01-02".to_string(), "2025-01-03".to_string()]
    );
}

#[wasm_bindgen_test]
fn ticker_names_round_trip() {
    let mut perf = build_perf();
    let names: Vec<String> =
        serde_wasm_bindgen::from_value(perf.get_ticker_names().unwrap()).unwrap();
    assert_eq!(names, vec!["TARGET", "BENCH"]);
    assert_eq!(perf.get_benchmark_idx(), Some(1));
    assert_eq!(perf.get_frequency().as_deref(), Some("daily"));

    perf.reset_bench_ticker(JsValue::from("TARGET")).unwrap();
    assert_eq!(perf.get_benchmark_idx(), Some(0));
}

// NumPy least squares and sample statistics on two twelve-day vectors.
// 60-digit Decimal gross products for compounded returns and Calmar.
// ACT/365F for
// growth and 252 sessions for arithmetic means, sample volatility and
// full-sample downside RMS. R-7 quantiles, fractional tail mass, Gaussian
// one-period 5% quantile. Allow 1e-12 for binary rounding and inverse CDF.
fn check_values(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (value, control) in actual.iter().zip(expected) {
        assert!((value - control).abs() < 1e-12, "{value} != {control}");
    }
}

#[wasm_bindgen_test]
fn cagr_returns_per_ticker_vec() {
    let perf = build_perf();
    let values = typed_vec(
        perf.cagr(
            None,
            Some(JsValue::from(
                JsDayCountContext::new(None, None, None, None, None).unwrap(),
            )),
        )
        .unwrap(),
    );
    check_values(&values, &[2.293051845668717, 1.686098368917156]);
}

#[wasm_bindgen_test]
fn sharpe_sortino_volatility_and_mean() {
    let perf = build_perf();
    check_values(
        &typed_vec(perf.sharpe(JsValue::from(0.0)).unwrap()),
        &[4.515346001644071, 4.711788740744926],
    );
    check_values(
        &typed_vec(perf.sortino(JsValue::from(0.0)).unwrap()),
        &[8.808981350016712, 9.32493284820723],
    );
    check_values(
        &typed_vec(perf.volatility(JsValue::from(true)).unwrap()),
        &[0.18603225526773579, 0.14707790143631058],
    );
    check_values(
        &typed_vec(perf.mean_return(JsValue::from(true)).unwrap()),
        &[0.84, 0.693],
    );
}

#[wasm_bindgen_test]
fn tail_metrics() {
    let perf = build_perf();
    check_values(
        &typed_vec(perf.value_at_risk(JsValue::from(0.95)).unwrap()),
        &[-0.01235, -0.0099],
    );
    check_values(
        &typed_vec(perf.expected_shortfall(JsValue::from(0.95)).unwrap()),
        &[-0.014, -0.011],
    );
    check_values(
        &typed_vec(perf.parametric_var(JsValue::from(0.95), None).unwrap()),
        &[-0.015942592092676785, -0.012489629578323369],
    );
    check_values(
        &typed_vec(perf.tail_ratio(JsValue::from(0.95)).unwrap()),
        &[1.5668016194331984, 1.606060606060606],
    );
}

#[wasm_bindgen_test]
fn drawdown_scalars_match_panel_width() {
    let perf = build_perf();
    check_values(&typed_vec(perf.max_drawdown().unwrap()), &[-0.014, -0.011]);
    check_values(
        &typed_vec(perf.calmar().unwrap()),
        &[163.7894175477655, 153.28166990155964],
    );
}

#[wasm_bindgen_test]
fn globally_invalid_cornish_fisher_series_are_missing() {
    // Both bounded near-uniform series have negative unbiased excess kurtosis
    // (about -1.37 and -1.21 over 12 returns), so the CF cubic coefficient
    // 9K - 12S^2 is negative and neither curve is ordered over all real z.
    let values = typed_vec(
        build_perf()
            .cornish_fisher_var(JsValue::from(0.95), None)
            .unwrap(),
    );
    assert_eq!(values.len(), 2);
    assert!(values.iter().all(|value| value.is_nan()));
}

// ---- Vector outputs ----

#[wasm_bindgen_test]
fn cumulative_and_drawdown_series_are_per_ticker_panels() {
    let perf = build_perf();
    let cum = typed_matrix(perf.cumulative_returns().unwrap());
    assert_eq!(cum.len(), 2);
    check_values(
        &cum[0],
        &[
            0.012,
            0.005928,
            0.024034704,
            0.012770322256,
            0.021885255156304,
            0.025972796176929217,
            0.011609177030452207,
            0.0328529697480917,
            0.03905008756658025,
            0.030737686866047612,
            0.044137276795306234,
            0.039960727688125,
        ],
    );
    check_values(
        &cum[1],
        &[
            0.009,
            0.004964,
            0.02003846,
            0.01085811386,
            0.01692326254316,
            0.0220078788558758,
            0.010765792188461167,
            0.027948810655665006,
            0.032060605898287665,
            0.02586824226289794,
            0.03612692468552692,
            0.03301854391147034,
        ],
    );

    let dd = typed_matrix(perf.get_drawdown_series());
    assert_eq!(dd.len(), 2);
    check_values(
        &dd[0],
        &[
            0., -0.006, 0., -0.011, -0.002099, 0., -0.014, 0., 0., -0.008, 0., -0.004,
        ],
    );
    check_values(
        &dd[1],
        &[
            0., -0.004, 0., -0.009, -0.003054, 0., -0.011, 0., 0., -0.006, 0., -0.003,
        ],
    );
}

#[wasm_bindgen_test]
fn periodic_returns_are_ticker_major_points_and_reconcile() {
    let dates = vec![
        "2025-01-29".to_string(),
        "2025-01-30".to_string(),
        "2025-01-31".to_string(),
        "2025-02-03".to_string(),
    ];
    let returns = vec![vec![0.01, 0.02, -0.01], vec![0.005, -0.002, 0.015]];
    let names = vec!["FUND".to_string(), "BENCH".to_string()];
    let perf =
        JsPerformance::new(return_panel(&dates, &returns, &names, "BENCH", "daily")).unwrap();

    let outer = perf
        .periodic_returns(JsValue::from("monthly"))
        .unwrap()
        .dyn_into::<Array>()
        .expect("expected ticker-major outer Array");
    assert_eq!(outer.length(), 2);

    let cumulative = typed_matrix(perf.cumulative_returns().unwrap());
    assert_eq!(cumulative.len(), 2);
    // Gross product worksheet, monthly and cumulative decimal returns.
    let monthly = [[0.0302, -0.01], [0.00299, 0.015]];
    check_values(&cumulative[0], &[0.01, 0.0302, 0.019898]);
    check_values(&cumulative[1], &[0.005, 0.00299, 0.01803485]);
    for ticker_idx in 0..outer.length() {
        let points = outer
            .get(ticker_idx)
            .dyn_into::<Array>()
            .expect("expected point Array");
        assert_eq!(points.length(), 2);

        let point_dates: Vec<String> = (0..points.length())
            .map(|point_idx| {
                Reflect::get(&points.get(point_idx), &JsValue::from_str("date"))
                    .unwrap()
                    .as_string()
                    .unwrap()
            })
            .collect();
        assert_eq!(point_dates, vec!["2025-01-31", "2025-02-03"]);

        for point_idx in 0..points.length() {
            let value = Reflect::get(&points.get(point_idx), &JsValue::from_str("value"))
                .unwrap()
                .as_f64()
                .unwrap();
            assert!((value - monthly[ticker_idx as usize][point_idx as usize]).abs() < 1e-12);
        }
    }
}

#[wasm_bindgen_test]
fn periodic_returns_reject_unknown_frequency() {
    let error = build_perf()
        .periodic_returns(JsValue::from("hourly".to_string()))
        .expect_err("hourly must not be accepted");
    let message: String = error
        .dyn_into::<js_sys::Error>()
        .expect("frequency errors should be JavaScript Error objects")
        .message()
        .into();
    assert!(
        message.contains("unknown period kind 'hourly'"),
        "{message}"
    );
}

#[wasm_bindgen_test]
fn correlation_matrix_is_square() {
    let perf = build_perf();
    let result = perf.correlation_matrix().unwrap();
    assert!(!Reflect::has(&result, &JsValue::from("repaired")).unwrap());
    let mat: Vec<Vec<f64>> =
        serde_wasm_bindgen::from_value(Reflect::get(&result, &JsValue::from("matrix")).unwrap())
            .unwrap();
    assert_eq!(mat.len(), 2);
    check_values(&mat[0], &[1.0, 0.99636655556182]);
    check_values(&mat[1], &[0.99636655556182, 1.0]);
}

// ---- Benchmark / greeks ----

#[wasm_bindgen_test]
fn beta_and_greeks_return_per_ticker_structs() {
    let perf = build_perf();
    let betas: serde_json::Value = serde_wasm_bindgen::from_value(perf.beta().unwrap()).unwrap();
    assert_eq!(betas.as_array().unwrap().len(), 2);

    let greeks: serde_json::Value =
        serde_wasm_bindgen::from_value(perf.greeks(JsValue::from(0.0)).unwrap()).unwrap();
    assert_eq!(greeks.as_array().unwrap().len(), 2);
    for (i, (alpha, beta)) in [(-0.03335980937251819, 1.2602594651840087), (0.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        assert!((betas[i]["beta"].as_f64().unwrap() - beta).abs() < 1e-12);
        assert!((greeks[i]["beta"].as_f64().unwrap() - beta).abs() < 1e-12);
        assert!((greeks[i]["alpha"].as_f64().unwrap() - alpha).abs() < 1e-12);
    }
}

#[wasm_bindgen_test]
fn degenerate_beta_and_greeks_preserve_javascript_nan() {
    let dates = vec!["2024-12-31".to_string(), "2025-01-01".to_string()];
    let returns = vec![vec![0.01], vec![0.01]];
    let names = vec!["TARGET".to_string(), "BENCH".to_string()];
    let perf =
        JsPerformance::new(return_panel(&dates, &returns, &names, "BENCH", "daily")).unwrap();

    let betas = perf
        .beta()
        .unwrap()
        .dyn_into::<Array>()
        .expect("beta results should be an array");
    let beta = betas.get(0);
    for field in ["beta", "std_err", "ci_lower", "ci_upper"] {
        let value = Reflect::get(&beta, &JsValue::from_str(field)).expect("missing beta field");
        assert!(
            value
                .as_f64()
                .expect("beta field should be numeric")
                .is_nan(),
            "{field} should be JavaScript NaN"
        );
    }

    let greeks = perf
        .greeks(JsValue::from(0.0))
        .unwrap()
        .dyn_into::<Array>()
        .expect("greeks results should be an array");
    let greek = greeks.get(0);
    for field in ["alpha", "beta", "r_squared", "adjusted_r_squared"] {
        let value = Reflect::get(&greek, &JsValue::from_str(field)).expect("missing greeks field");
        assert!(
            value
                .as_f64()
                .expect("greeks field should be numeric")
                .is_nan(),
            "{field} should be JavaScript NaN"
        );
    }
}

#[wasm_bindgen_test]
fn greeks_optional_risk_free_rate_changes_alpha() {
    let dates = vec![
        "2024-12-31".to_string(),
        "2025-01-01".to_string(),
        "2025-01-02".to_string(),
        "2025-01-03".to_string(),
        "2025-01-04".to_string(),
        "2025-01-05".to_string(),
    ];
    let benchmark = vec![-0.02, -0.01, 0.0, 0.01, 0.02];
    let target = vec![-0.04, -0.02, 0., 0.02, 0.04];
    let names = vec!["TARGET".to_string(), "BENCH".to_string()];
    let perf = JsPerformance::new(return_panel(
        &dates,
        &[target, benchmark],
        &names,
        "BENCH",
        "monthly",
    ))
    .unwrap();

    let zero: serde_json::Value =
        serde_wasm_bindgen::from_value(perf.greeks(JsValue::from(0.0)).unwrap()).unwrap();
    let nonzero: serde_json::Value =
        serde_wasm_bindgen::from_value(perf.greeks(JsValue::from(0.12)).unwrap()).unwrap();
    let zero_alpha = zero[0]["alpha"].as_f64().unwrap();
    let nonzero_alpha = nonzero[0]["alpha"].as_f64().unwrap();

    assert!(zero_alpha.abs() < 1e-12);
    // Beta two, zero raw intercept. Jensen alpha is twelve monthly cash rates.
    assert!((nonzero_alpha - 0.11386551521499655).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn rolling_greeks_emit_dates_alphas_betas() {
    let perf = build_perf();
    let raw = perf
        .rolling_greeks(JsValue::from(0.0), JsValue::from(5.0), JsValue::from(0.0))
        .unwrap();
    let date_array: Array = Reflect::get(&raw, &JsValue::from_str("dates"))
        .unwrap()
        .dyn_into()
        .unwrap();
    let alphas = obj_typed_vec(&raw, "alphas");
    let betas = obj_typed_vec(&raw, "betas");
    assert_eq!(date_array.length() as usize, alphas.len());
    assert_eq!(alphas.len(), betas.len());
    // Five-observation OLS windows. Intercepts annualized at 252 sessions.
    check_values(
        &alphas,
        &[
            0.029483735571878427,
            -0.10232989690721642,
            -0.06855574043261262,
            -0.04710979228486693,
            -0.01605015045135448,
            -0.11176210705182688,
            0.012918133129303011,
            0.005422423556058847,
        ],
    );
    check_values(
        &betas,
        &[
            1.2597061909758656,
            1.2331042382588777,
            1.226705490848586,
            1.241839762611276,
            1.2532597793380145,
            1.2463891248937977,
            1.2674062739097174,
            1.2678369195922992,
        ],
    );
}

#[wasm_bindgen_test]
fn rolling_returns_match_dated_series_shape() {
    let perf = build_perf();
    let raw = perf
        .rolling_returns(JsValue::from(0.0), JsValue::from(3.0))
        .unwrap();
    let date_array: Array = Reflect::get(&raw, &JsValue::from_str("dates"))
        .unwrap()
        .dyn_into()
        .unwrap();
    let values = obj_typed_vec(&raw, "values");
    assert_eq!(values.len(), date_array.length() as usize);
    check_values(
        &values,
        &[
            0.024034704,
            0.000761188,
            0.015863218,
            0.001892604,
            -0.001146504,
            0.010732824,
            0.012746236,
            0.018908992,
            0.010925376,
            0.000876416,
        ],
    );
    let label = Reflect::get(&raw, &JsValue::from_str("value_column"))
        .unwrap()
        .as_string();
    assert_eq!(label.as_deref(), Some("return"));
}

#[wasm_bindgen_test]
fn multi_factor_greeks_resolves_to_struct() {
    let perf = build_perf();
    let fx = fixture();
    let raw = perf
        .multi_factor_greeks(
            JsValue::from(0.0),
            to_f64_matrix(&fx.factors),
            JsValue::from(0.0),
        )
        .unwrap();
    let value: serde_json::Value = serde_wasm_bindgen::from_value(raw).unwrap();
    assert!((value["alpha"].as_f64().unwrap() + 0.14011631052190632).abs() < 1e-12);
    let betas: Vec<f64> = serde_json::from_value(value["betas"].clone()).unwrap();
    check_values(&betas, &[1.5515475868464779, 0.00838517717067892]);
}

// ---- Lookback & aggregation ----

#[wasm_bindgen_test]
fn lookback_returns_emit_mtd_qtd_ytd_fytd_arrays() {
    let perf = build_perf();
    let raw = perf
        .lookback_returns(Some(JsValue::from("2025-01-12")), None)
        .unwrap();
    let value: serde_json::Value = serde_wasm_bindgen::from_value(raw).unwrap();
    for period in ["mtd", "qtd", "ytd", "fytd"] {
        let returns: Vec<f64> = serde_json::from_value(value[period].clone()).unwrap();
        check_values(&returns, &[0.039960727688125, 0.03301854391147034]);
    }
}

#[wasm_bindgen_test]
fn period_stats_emit_win_rate() {
    let perf = build_perf();
    let raw = perf
        .period_stats(
            JsValue::from(0.0),
            JsValue::from("weekly".to_string()),
            None,
        )
        .unwrap();
    let value: serde_json::Value = serde_wasm_bindgen::from_value(raw).unwrap();
    // Weeks ending January 5 and 12 are both positive.
    assert_eq!(value["win_rate"].as_f64(), Some(1.0));
    assert_eq!(value["wins"], 2);
    assert!((value["best"].as_f64().unwrap() - 0.021885255156304).abs() < 1e-12);
    assert!((value["worst"].as_f64().unwrap() - 0.017688358297190857).abs() < 1e-12);
}

// ---- Mutators ----

#[wasm_bindgen_test]
fn reset_date_range_narrows_active_dates() {
    let mut perf = build_perf();
    let dates = perf.get_dates();
    assert_eq!(dates.len(), fixture().dates.len());
    assert_eq!(perf.get_active_dates(), dates);

    perf.reset_date_range(JsValue::from("2025-01-05"), JsValue::from("2025-01-10"))
        .unwrap();
    let active = perf.get_active_dates();
    assert!(active.first().map(String::as_str) == Some("2025-01-05"));
    assert!(active.last().map(String::as_str) == Some("2025-01-10"));
    assert_eq!(perf.get_dates(), dates);
}
