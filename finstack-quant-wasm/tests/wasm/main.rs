//! Integration tests for `finstack-quant-wasm`.

// Reads `src/api` from disk, so it runs natively only.
#[cfg(not(target_arch = "wasm32"))]
mod boundary_signatures;
mod return_shapes;
mod wasm_analytics;
mod wasm_attribution;
mod wasm_cashflows;
mod wasm_core_market_data;
mod wasm_core_primitives;
mod wasm_credit_factor_hierarchy;
mod wasm_curve_fit;
mod wasm_econ;
mod wasm_features;
mod wasm_fixed_income;
mod wasm_implied_vol;
mod wasm_math;
mod wasm_metric_keys;
mod wasm_models_closed_form;
mod wasm_models_correlation;
mod wasm_models_credit;
mod wasm_models_liquidity;
mod wasm_models_volatility;
mod wasm_numerical;
mod wasm_portfolio;
mod wasm_scenarios;
mod wasm_statements;
mod wasm_statements_analytics;
mod wasm_valuations;

/// Serialize a test input the way JavaScript callers build it: maps become
/// plain objects (JSON-compatible), never ES `Map`s.
#[cfg(target_arch = "wasm32")]
pub(crate) fn js_object<T: serde::Serialize>(value: &T) -> wasm_bindgen::JsValue {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .expect("JSON-compatible test input")
}
