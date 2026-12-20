//! WASM bindings for the portfolio factor-model workflows: the stateful
//! `FactorModel` handle, strategy weight allocation, factor stress, position
//! what-if and the credit volatility report.

use super::JsPortfolio;
use crate::api::core::market_context::JsMarketContext;
use crate::api::models::factor::credit::JsCreditFactorModel;
use crate::utils::date::parse_iso_date;
use crate::utils::input::{
    from_js_json, invalid_type, js_bool, js_object_prop, js_string, json_text,
};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_factor::{FactorId, FactorModelConfig};
use finstack_quant_portfolio::allocation::{
    self, AllocationCovarianceProvenance, WeightAllocationResult, WeightAllocationSpec,
};
use finstack_quant_portfolio::factor_model::{self as fm, FactorModel, PositionChange};
use finstack_quant_portfolio::sensitivity::SensitivityMatrixJson;
use wasm_bindgen::prelude::*;

/// Convert `[factorId, shift]` pairs into Rust factor stresses.
fn parse_stresses(stresses: &JsValue) -> Result<Vec<(FactorId, f64)>, JsValue> {
    let stresses: Vec<(String, f64)> = from_js_json(stresses, "stresses")?;
    Ok(stresses
        .into_iter()
        .map(|(factor_id, shift)| (FactorId::new(factor_id), shift))
        .collect())
}

/// Portfolio factor-risk model built once from a `FactorModelConfig`.
///
/// Holds the factor definitions, covariance matrix, dependency matcher and
/// sensitivity engine so repeated analyses reuse one validated model. Build
/// it with `FactorModel.fromConfig`; call `free()` when done.
///
/// @example
/// ```typescript
/// import init, { portfolio } from "finstack-quant-wasm";
/// await init();
/// const model = portfolio.FactorModel.fromConfig({
///   factors: [
///     {
///       id: "usd_rates",
///       factor_type: "rates",
///       market_mapping: { curve_parallel: { curve_ids: ["USD-OIS"], units: "rate_bp" } },
///     },
///   ],
///   covariance: { factor_ids: ["usd_rates"], n: 1, data: [0.0001] },
///   matching: {
///     mapping_table: [{ dependency_filter: {}, attribute_filter: {}, factor_id: "usd_rates" }],
///   },
///   risk_measure: "variance",
/// });
/// model.free();
/// ```
#[wasm_bindgen(js_name = FactorModel)]
pub struct JsFactorModel {
    pub(crate) inner: FactorModel,
}

#[wasm_bindgen(js_class = FactorModel)]
impl JsFactorModel {
    /// Build a factor model from a declarative configuration.
    ///
    /// @param config - `FactorModelConfig` object or JSON: factor definitions, covariance matrix (axes in factor order), matching rules, pricing mode, bump sizes and risk measure.
    /// @returns A validated `FactorModel` handle.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` (kind `invalid_type`) if `config` is not a JSON
    /// string or plain object, and a `FinstackError` (kind `validation`) if it
    /// does not match the `FactorModelConfig` schema, a matching rule names an
    /// undeclared factor, or the covariance axes do not align with the factors.
    #[wasm_bindgen(js_name = fromConfig)]
    pub fn from_config(
        #[wasm_bindgen(unchecked_param_type = "FactorModelConfig | string")] config: JsValue,
    ) -> Result<JsFactorModel, JsValue> {
        let config: FactorModelConfig = from_js_json(&config, "config")?;
        FactorModel::from_config(config)
            .map(|inner| JsFactorModel { inner })
            .map_err(to_js_err)
    }

    /// Match every position's market dependencies to the configured factors.
    ///
    /// Returns the `FactorAssignmentReport`: per-position `assignments` and
    /// the `unmatched` dependencies. Credit matching uses the exact
    /// `credit::issuer_id` row first. An unknown name needs an explicit
    /// `credit_hierarchical.proxies` entry to receive systematic exposure.
    /// A proxy supplies no issuer residual volatility or issuer attribution.
    /// @param portfolio - Built portfolio whose instrument dependencies are mapped.
    /// @param market - `core.MarketContext` handle used to resolve credit-index aggregates.
    /// @returns The `FactorAssignmentReport`.
    ///
    /// # Errors
    ///
    /// Throws a `FinstackError` (kind `not_found`) if a referenced credit
    /// index is missing from `market`, and kind `validation` if the unmatched
    /// policy is strict and a dependency cannot be mapped.
    #[wasm_bindgen(js_name = assignFactors, unchecked_return_type = "FactorAssignmentReport")]
    pub fn assign_factors(
        &self,
        portfolio: &JsPortfolio,
        market: &JsMarketContext,
    ) -> Result<JsValue, JsValue> {
        let report = self
            .inner
            .assign_factors(&portfolio.inner, market.inner())
            .map_err(to_js_err)?;
        to_js_value(&report)
    }

    /// Compute the weighted position-by-factor sensitivity matrix.
    ///
    /// Returns the sensitivity-matrix wire object (`base_currency`,
    /// `position_ids`, `factor_ids`, `data` rows), the same shape
    /// `computeFactorSensitivities` returns and `models.factor.risk.decomposeFactors` accepts.
    /// @param portfolio - Built portfolio; its base currency is the reporting currency of every sensitivity.
    /// @param market - `core.MarketContext` handle bumped by the sensitivity engine, including FX for cross-currency positions.
    /// @param asOf - ISO-8601 valuation date for sensitivities and spot FX.
    /// @returns The `SensitivityMatrixJson` object.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` (kind `invalid_type`) if `asOf` is not a string,
    /// and a `FinstackError` if it is not an ISO date or factor assignment,
    /// sensitivity generation or FX conversion fails.
    #[wasm_bindgen(js_name = computeSensitivities, unchecked_return_type = "SensitivityMatrixJson")]
    pub fn compute_sensitivities(
        &self,
        portfolio: &JsPortfolio,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let as_of = parse_iso_date(&js_string(&as_of, "asOf")?)?;
        let matrix = self
            .inner
            .compute_sensitivities(&portfolio.inner, market.inner(), as_of)
            .map_err(to_js_err)?;
        to_js_value(&SensitivityMatrixJson::from_matrix(
            &matrix,
            portfolio.inner.base_currency,
        ))
    }

    /// Decompose portfolio risk into factor and residual contributions.
    ///
    /// Returns the `RiskDecomposition` in the configured risk measure's units.
    /// @param portfolio - Built portfolio to analyze.
    /// @param market - `core.MarketContext` handle used for sensitivity generation.
    /// @param asOf - ISO-8601 valuation date of the analysis.
    /// @returns The `RiskDecomposition`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` (kind `invalid_type`) if `asOf` is not a string,
    /// and a `FinstackError` if it is not an ISO date or factor assignment,
    /// sensitivity or decomposition fails.
    #[wasm_bindgen(js_name = analyze, unchecked_return_type = "RiskDecomposition")]
    pub fn analyze(
        &self,
        portfolio: &JsPortfolio,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let as_of = parse_iso_date(&js_string(&as_of, "asOf")?)?;
        let decomposition = self
            .inner
            .analyze(&portfolio.inner, market.inner(), as_of)
            .map_err(to_js_err)?;
        to_js_value(&decomposition)
    }

    /// Run a position remove/resize what-if against the model's baseline.
    ///
    /// Returns the `WhatIfResult`: the `before` and `after` risk
    /// decompositions and the per-factor `delta`.
    /// @param portfolio - Built portfolio the changes are applied to.
    /// @param market - `core.MarketContext` handle holding the curves, quotes and FX data.
    /// @param asOf - ISO-8601 valuation date.
    /// @param changes - Array of `PositionChange` objects: `{ kind: "remove", position_id }` or `{ kind: "resize", position_id, new_quantity }`.
    /// @returns The `WhatIfResult`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` (kind `invalid_type`) for a mistyped argument, and a
    /// `FinstackError` if the changes are malformed, `asOf` is not an ISO
    /// date, a change names an unknown position, or the analysis fails.
    #[wasm_bindgen(js_name = positionWhatIf, unchecked_return_type = "WhatIfResult")]
    pub fn position_what_if(
        &self,
        portfolio: &JsPortfolio,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "PositionChange[] | string")] changes: JsValue,
    ) -> Result<JsValue, JsValue> {
        let as_of = parse_iso_date(&js_string(&as_of, "asOf")?)?;
        let changes: Vec<PositionChange> = from_js_json(&changes, "changes")?;
        let result = self
            .inner
            .position_what_if(&portfolio.inner, market.inner(), as_of, &changes)
            .map_err(to_js_err)?;
        to_js_value(&result)
    }

    /// Shock factors, reprice, and decompose risk under the stressed market.
    ///
    /// Returns the `StressResult`: base-currency `total_pnl`, per-position
    /// `position_pnl`, and the `stressed_decomposition`.
    /// @param portfolio - Built portfolio whose positions are revalued.
    /// @param market - `core.MarketContext` handle holding the unstressed market.
    /// @param asOf - ISO-8601 valuation date for both endpoints.
    /// @param stresses - Array of `[factorId, shift]` pairs; each shift is in the factor's configured market-mapping units.
    /// @returns The `StressResult`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` (kind `invalid_type`) for a mistyped argument, and a
    /// `FinstackError` if the stresses are malformed, `asOf` is not an ISO
    /// date, a stress names an unknown factor, or repricing or decomposition
    /// fails.
    #[wasm_bindgen(js_name = factorStress, unchecked_return_type = "StressResult")]
    pub fn factor_stress(
        &self,
        portfolio: &JsPortfolio,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "[string, number][] | string")] stresses: JsValue,
    ) -> Result<JsValue, JsValue> {
        let as_of = parse_iso_date(&js_string(&as_of, "asOf")?)?;
        let stresses = parse_stresses(&stresses)?;
        let result = self
            .inner
            .factor_stress(&portfolio.inner, market.inner(), as_of, &stresses)
            .map_err(to_js_err)?;
        to_js_value(&result)
    }

    /// Shock factors and reprice without decomposing stressed risk.
    ///
    /// Returns the `StressPnl`: base-currency `total_pnl` and per-position
    /// `position_pnl` (loss negative).
    /// @param portfolio - Built portfolio whose positions are revalued.
    /// @param market - `core.MarketContext` handle holding the unstressed market.
    /// @param asOf - ISO-8601 valuation date for both endpoints.
    /// @param stresses - Array of `[factorId, shift]` pairs; each shift is in the factor's configured market-mapping units.
    /// @returns The `StressPnl`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` (kind `invalid_type`) for a mistyped argument, and a
    /// `FinstackError` if the stresses are malformed, `asOf` is not an ISO
    /// date, a stress names an unknown factor, or repricing fails.
    #[wasm_bindgen(js_name = factorStressPnl, unchecked_return_type = "StressPnl")]
    pub fn factor_stress_pnl(
        &self,
        portfolio: &JsPortfolio,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "[string, number][] | string")] stresses: JsValue,
    ) -> Result<JsValue, JsValue> {
        let as_of = parse_iso_date(&js_string(&as_of, "asOf")?)?;
        let stresses = parse_stresses(&stresses)?;
        let result = self
            .inner
            .factor_stress_pnl(&portfolio.inner, market.inner(), as_of, &stresses)
            .map_err(to_js_err)?;
        to_js_value(&result)
    }
}

fn check_js_sequence_len(value: &JsValue, label: &str) -> Result<Option<usize>, JsValue> {
    if value.dyn_ref::<js_sys::DataView>().is_some() {
        return Err(invalid_type(label, "DataView is not a JSON sequence"));
    }
    if js_sys::Array::is_array(value) || js_sys::ArrayBuffer::is_view(value) {
        let width = js_object_prop(&js_sys::Object::from(value.clone()), "length")
            .map_err(|_| invalid_type(label, "cannot read sequence length"))?;
        return Ok(width.as_f64().map(|n| n as usize));
    }
    Ok(None)
}

// The strict JSON bridge copies JS arrays. Bound covariance axes, typed arrays,
// and return histories first so oversized inputs cannot materialize in WASM memory.
fn check_allocation_axes(value: &JsValue, path: &[&str]) -> Result<(), JsValue> {
    let root = if path.len() > 1 && value.is_object() {
        js_object_prop(&js_sys::Object::from(value.clone()), path[0])
            .map_err(|_| invalid_type(path[0], "cannot read allocation property"))?
    } else {
        value.clone()
    };
    if !root.is_object() {
        return Ok(());
    }
    let root_obj = js_sys::Object::from(root);
    if let Ok(covariance) = js_object_prop(&root_obj, "covariance")
        && covariance.is_object()
    {
        let cov_obj = js_sys::Object::from(covariance);
        for axis in ["strategy_ids", "column_ids"] {
            if let Ok(ids) = js_object_prop(&cov_obj, axis)
                && let Some(n) = check_js_sequence_len(&ids, axis)?
            {
                AllocationCovarianceProvenance::check_shape(n, n).map_err(to_js_err)?;
            }
        }
        if let Ok(values) = js_object_prop(&cov_obj, "values") {
            if let Some(rows) = values.dyn_ref::<js_sys::Array>() {
                let n = rows.length() as usize;
                AllocationCovarianceProvenance::check_shape(n, n).map_err(to_js_err)?;
                for row in rows.iter() {
                    if let Some(columns) = check_js_sequence_len(&row, "covariance.values")? {
                        AllocationCovarianceProvenance::check_shape(columns, columns)
                            .map_err(to_js_err)?;
                        AllocationCovarianceProvenance::check_shape(n, columns)
                            .map_err(to_js_err)?;
                    }
                }
            } else if let Some(len) = check_js_sequence_len(&values, "covariance.values")?
                && len.saturating_mul(2 * std::mem::size_of::<f64>())
                    > finstack_quant_core::math::MAX_WORKSPACE_BYTES
            {
                return Err(to_js_err(
                    finstack_quant_portfolio::Error::contract_limit_exceeded(
                        "allocation covariance bytes",
                        len.saturating_mul(2 * std::mem::size_of::<f64>()),
                        finstack_quant_core::math::MAX_WORKSPACE_BYTES,
                    ),
                ));
            }
        }
    }
    if let Ok(strategies) = js_object_prop(&root_obj, "strategies")
        && let Some(rows) = strategies.dyn_ref::<js_sys::Array>()
    {
        let mut total_returns = 0usize;
        for row in rows.iter() {
            if row.is_object()
                && let Ok(returns) = js_object_prop(&js_sys::Object::from(row), "returns")
                && let Some(len) = check_js_sequence_len(&returns, "strategies.returns")?
            {
                total_returns = total_returns.saturating_add(len);
                let bytes = total_returns.saturating_mul(2 * std::mem::size_of::<f64>());
                if bytes > finstack_quant_core::math::MAX_WORKSPACE_BYTES {
                    return Err(to_js_err(
                        finstack_quant_portfolio::Error::contract_limit_exceeded(
                            "allocation return history bytes",
                            bytes,
                            finstack_quant_core::math::MAX_WORKSPACE_BYTES,
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Allocate strategy weights and exact capital amounts from a `WeightAllocationSpec`.
///
/// Returns the `WeightAllocationResult` object (complete replay `source`, `scheme`, per-strategy
/// `allocations` with exact canonical `capital` strings and `capital_f64`
/// presentation views, and portfolio/solver `diagnostics`). Exact fixed weights
/// and risk budgets must each sum exactly to `1` in their respective schemes.
/// Inverse volatility requires aligned dates, sampling, cutoff date, return
/// basis, currency and treatment of fees and flows. Risk budgeting requires
/// both `strategy_ids` and `column_ids` in sleeve order, the covariance matrix,
/// horizon, source, currency, return basis and cutoff date. It uses deterministic cyclic coordinate
/// descent on strictly positive-definite active correlation blocks while
/// admitting singular inactive sleeves.
/// @param spec - `WeightAllocationSpec` object or JSON selecting the allocation scheme, exact `total_capital`, explicit `capital_decimal_places`, strategy inputs, and required provenance metadata.
/// @returns The allocation with its ordered source request, exact decimal capital strings and checked diagnostics.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `spec` is not a JSON string
/// or plain object, a `FinstackError` with kind `validation` if it violates
/// the `WeightAllocationSpec` schema, scheme separation, aligned sample rules,
/// exact sum checks, matrix size or work limits, or active-block positive definiteness, and a
/// `FinstackError` with kind `computation` if positive weights/capitals
/// overflow or underflow or risk-budget solver sweeps are exhausted.
#[wasm_bindgen(js_name = allocateWeights, unchecked_return_type = "WeightAllocationResult")]
pub fn allocate_weights(
    #[wasm_bindgen(unchecked_param_type = "WeightAllocationSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    check_allocation_axes(&spec, &["covariance", "values"])?;
    let spec = {
        let text = json_text(&spec, "spec")?;
        WeightAllocationSpec::from_json(&text).map_err(to_js_err)?
    };
    let result = allocation::allocate_weights(&spec).map_err(to_js_err)?;
    to_js_value(&result)
}

/// Replay the original allocation once and verify every ordered row and diagnostic.
///
/// @param result - Allocation result or JSON text including its complete source request, ordered rows, exact decimal amounts and solver diagnostics.
/// @returns The verified `WeightAllocationResult` object, including its source.
/// @throws A TypeError with kind invalid_type for unsupported inputs, or a FinstackError with kind validation if decoding, size checks or replay fail.
#[wasm_bindgen(js_name = validateWeightAllocationResult, unchecked_return_type = "WeightAllocationResult")]
pub fn validate_weight_allocation_result(
    #[wasm_bindgen(unchecked_param_type = "WeightAllocationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    check_allocation_axes(&result, &["source", "covariance", "values"])?;
    let verified = {
        let text = json_text(&result, "result")?;
        WeightAllocationResult::from_json(&text).map_err(to_js_err)?
    };
    to_js_value(&verified)
}

/// Build a credit volatility report from a risk decomposition and a credit factor model.
///
/// Rolls the decomposition's factor contributions up by credit-hierarchy
/// level. Returns the `CreditVolReport`: `total`, `measure`, the `generic`
/// credit-factor contribution, `by_level` rollups, `idiosyncratic_total` and,
/// when requested, `by_position` rows.
/// @param decomposition - `RiskDecomposition` object or JSON, e.g. the output of `models.factor.risk.decomposeFactors`.
/// @param model - `models.factor.credit.CreditFactorModel` handle whose hierarchy names the levels.
/// @param byPosition - `true` to include the per-position breakdown; `false` leaves `by_position` `null`.
/// @returns The `CreditVolReport`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `decomposition` is not a JSON
/// string or plain object or `byPosition` is not a boolean, and a
/// `FinstackError` (kind `validation`) if `decomposition` does not match the
/// `RiskDecomposition` schema or holds a factor contribution that is neither
/// the generic credit factor nor a bucket of one of `model`'s hierarchy levels.
#[wasm_bindgen(js_name = buildCreditVolReport, unchecked_return_type = "CreditVolReport")]
pub fn build_credit_vol_report(
    #[wasm_bindgen(unchecked_param_type = "RiskDecomposition | string")] decomposition: JsValue,
    model: &JsCreditFactorModel,
    #[wasm_bindgen(js_name = "byPosition", unchecked_param_type = "boolean")] by_position: JsValue,
) -> Result<JsValue, JsValue> {
    let decomposition: finstack_quant_factor::risk::RiskDecomposition =
        from_js_json(&decomposition, "decomposition")?;
    let by_position = js_bool(&by_position, "byPosition")?;
    let report = fm::build_credit_vol_report(&decomposition, &model.inner, by_position)
        .map_err(to_js_err)?;
    to_js_value(&report)
}
