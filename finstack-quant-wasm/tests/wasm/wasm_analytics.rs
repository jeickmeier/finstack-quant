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

/// A return `PerformancePanel` as JSON text; a non-finite value is a `null` gap.
fn return_panel(
    dates: &[String],
    series: &[Vec<f64>],
    names: &[String],
    benchmark: &str,
    frequency: &str,
) -> JsValue {
    let series: Vec<Vec<Option<f64>>> = series
        .iter()
        .map(|row| row.iter().map(|&v| v.is_finite().then_some(v)).collect())
        .collect();
    // Fixtures state return-ending dates; explicitly supply their actual
    // chosen preceding opening valuation rather than relying on runtime inference.
    let first = time::Date::parse(
        &dates[0],
        &time::format_description::well_known::Iso8601::DATE,
    )
    .unwrap();
    let opening = (first - time::Duration::days(1)).to_string();
    let mut valuations = vec![opening];
    valuations.extend_from_slice(dates);
    let panel = serde_json::json!({
        "dates": valuations,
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
/// return + benchmark series, with TARGET as the benchmark for greeks etc.
fn build_perf() -> JsPerformance {
    let fx = fixture();
    // returns matrix is column-major in the binding: returns[i] is the column
    // for ticker i. Two columns => target series, benchmark series.
    let returns = vec![fx.returns.clone(), fx.benchmark.clone()];
    let names = vec!["TARGET".to_string(), "BENCH".to_string()];
    JsPerformance::new(return_panel(&fx.dates, &returns, &names, "BENCH", "daily")).unwrap()
}

// ---- Construction ----

#[wasm_bindgen_test]
fn from_returns_exposes_active_dates() {
    let perf = build_perf();
    // `getDates()` is the full constructed grid; `getActiveDates()` matches it
    // until a window is set.
    let dates = perf.get_dates();
    assert_eq!(dates.len(), fixture().dates.len());
    let active = perf.get_active_dates();
    assert_eq!(active, dates);
}

#[wasm_bindgen_test]
fn from_returns_exposes_ticker_specific_active_dates() {
    let dates = vec![
        "2025-01-01".to_string(),
        "2025-01-02".to_string(),
        "2025-01-03".to_string(),
        "2025-01-04".to_string(),
    ];
    let returns = vec![
        vec![0.01, 0.02, 0.03, 0.04],
        vec![f64::NAN, 0.04, 0.06, f64::NAN],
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
    let perf = build_perf();
    let names: Vec<String> =
        serde_wasm_bindgen::from_value(perf.get_ticker_names().unwrap()).unwrap();
    assert_eq!(names, vec!["TARGET", "BENCH"]);
    assert_eq!(perf.get_benchmark_idx(), Some(1));
    assert_eq!(perf.get_frequency().as_deref(), Some("daily"));
}

// ---- Scalar metrics ----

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
    assert_eq!(values.len(), 2);
    assert!(values.iter().all(|v| v.is_finite()));
}

#[wasm_bindgen_test]
fn sharpe_sortino_volatility_finite() {
    let perf = build_perf();
    for raw in [
        perf.sharpe(JsValue::from(0.0)).unwrap(),
        perf.sortino(JsValue::from(0.0)).unwrap(),
        perf.volatility(JsValue::from(true)).unwrap(),
        perf.mean_return(JsValue::from(true)).unwrap(),
    ] {
        let v = typed_vec(raw);
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|x| x.is_finite()));
    }
}

#[wasm_bindgen_test]
fn tail_metrics_finite() {
    let perf = build_perf();
    for raw in [
        perf.value_at_risk(JsValue::from(0.95))
            .expect("valid confidence"),
        perf.expected_shortfall(JsValue::from(0.95))
            .expect("valid confidence"),
        perf.parametric_var(JsValue::from(0.95), None)
            .expect("valid confidence"),
        perf.tail_ratio(JsValue::from(0.95))
            .expect("valid confidence"),
    ] {
        let v = typed_vec(raw);
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|x| x.is_finite()));
    }
}

#[wasm_bindgen_test]
fn drawdown_scalars_match_panel_width() {
    let perf = build_perf();
    let max_dd = typed_vec(perf.max_drawdown().unwrap());
    assert_eq!(max_dd.len(), 2);
    assert!(max_dd.iter().all(|v| v <= &0.0));

    let calmar = typed_vec(perf.calmar().unwrap());
    assert_eq!(calmar.len(), 2);
}

#[wasm_bindgen_test]
fn globally_invalid_cornish_fisher_is_an_explicit_error() {
    // This bounded near-uniform sample has negative excess kurtosis, so
    // its classical cubic polynomial cannot be ordered over all real z.
    assert!(
        build_perf()
            .cornish_fisher_var(JsValue::from(0.95), None)
            .is_err()
    );
}

// ---- Vector outputs ----

#[wasm_bindgen_test]
fn cumulative_and_drawdown_series_are_per_ticker_panels() {
    let perf = build_perf();
    let cum = typed_matrix(perf.cumulative_returns().unwrap());
    assert_eq!(cum.len(), 2);
    assert_eq!(cum[0].len(), fixture().dates.len());

    let dd = typed_matrix(perf.get_drawdown_series());
    assert_eq!(dd.len(), 2);
    assert!(dd[0].iter().all(|v| v <= &0.0));
}

#[wasm_bindgen_test]
fn periodic_returns_are_ticker_major_points_and_reconcile() {
    let dates = vec![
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

        let chained = (0..points.length()).fold(1.0, |wealth, point_idx| {
            let value = Reflect::get(&points.get(point_idx), &JsValue::from_str("value"))
                .unwrap()
                .as_f64()
                .unwrap();
            wealth * (1.0 + value)
        }) - 1.0;
        let final_cumulative = cumulative[ticker_idx as usize].last().unwrap();
        assert!((chained - final_cumulative).abs() < 1e-12);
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
    assert_eq!(mat[0].len(), 2);
    assert!((mat[0][0] - 1.0).abs() < 1e-12);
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
}

#[wasm_bindgen_test]
fn degenerate_beta_and_greeks_preserve_javascript_nan() {
    let dates = vec!["2025-01-01".to_string()];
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
        "2025-01-01".to_string(),
        "2025-01-02".to_string(),
        "2025-01-03".to_string(),
        "2025-01-04".to_string(),
        "2025-01-05".to_string(),
    ];
    let benchmark = vec![-0.02, -0.01, 0.0, 0.01, 0.02];
    let target: Vec<f64> = benchmark.iter().map(|&b| 2.0 * b).collect();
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
    assert!(nonzero_alpha > zero_alpha);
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
    assert!(!alphas.is_empty());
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
    assert!(!values.is_empty());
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
    assert!(value["alpha"].is_number());
    let betas = value["betas"].as_array().unwrap();
    assert_eq!(betas.len(), fx.factors.len());
}

// ---- Lookback & aggregation ----

#[wasm_bindgen_test]
fn lookback_returns_emit_mtd_qtd_ytd_fytd_arrays() {
    let perf = build_perf();
    let raw = perf
        .lookback_returns(Some(JsValue::from("2025-01-12")), None)
        .unwrap();
    let value: serde_json::Value = serde_wasm_bindgen::from_value(raw).unwrap();
    assert_eq!(value["mtd"].as_array().unwrap().len(), 2);
    assert_eq!(value["qtd"].as_array().unwrap().len(), 2);
    assert_eq!(value["ytd"].as_array().unwrap().len(), 2);
    assert_eq!(value["fytd"].as_array().unwrap().len(), 2);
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
    assert!(value["win_rate"].as_f64().is_some());
}

// ---- Mutators ----

#[wasm_bindgen_test]
fn reset_date_range_narrows_active_dates() {
    let mut perf = build_perf();
    let full_len = perf.get_dates().len();
    perf.reset_date_range(JsValue::from("2025-01-05"), JsValue::from("2025-01-10"))
        .unwrap();
    let active = perf.get_active_dates();
    assert!(active.first().map(String::as_str) == Some("2025-01-05"));
    assert!(active.last().map(String::as_str) == Some("2025-01-10"));
    // `dates()` keeps Rust semantics: the full constructed grid.
    assert_eq!(perf.get_dates().len(), full_len);
}

#[wasm_bindgen_test]
fn reset_bench_ticker_updates_index() {
    let mut perf = build_perf();
    perf.reset_bench_ticker(JsValue::from("TARGET")).unwrap();
    assert_eq!(perf.get_benchmark_idx(), Some(0));
}
