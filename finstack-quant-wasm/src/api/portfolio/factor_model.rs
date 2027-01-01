//! WASM bindings for the portfolio factor-model workflows: the stateful
//! `FactorModel` handle, factor stress, position what-if and the credit
//! risk report.

use super::JsPortfolio;
use crate::api::core::market_context::JsMarketContext;
use crate::api::models::factor::credit::JsCreditFactorModel;
use crate::utils::date::parse_iso_date;
use crate::utils::input::{from_js_json, js_bool, js_string};
use crate::utils::{keyed_result, to_js_err, to_js_value};
use finstack_quant_factor::{FactorId, FactorModelConfig, SensitivityMatrixJson};
use finstack_quant_portfolio::factor_model::{self as fm, FactorModel, PositionChange};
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
///   horizon_years: 1,
///   bump_config: { rates_bp: 1 },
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
    /// `position_ids`, `factor_ids`, `sensitivity_units`, `data` rows), the same shape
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
        to_js_value(&SensitivityMatrixJson::from_matrix(&matrix).map_err(to_js_err)?)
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

    /// Analyze only systematic risk, including authorized credit proxies.
    /// @param portfolio - Holdings in the common reporting currency.
    /// @param market - Market data for the factor sensitivities and currency conversion.
    /// @param asOf - ISO valuation date shared by all positions.
    /// @returns Signed factor allocations at the configured horizon without an issuer residual overlay.
    /// @throws TypeError for mistyped arguments or FinstackError for a bad date, required unmatched exposure, missing market data or invalid risk basis.
    #[wasm_bindgen(js_name = analyzeSystematic, unchecked_return_type = "RiskDecomposition")]
    pub fn analyze_systematic(
        &self,
        portfolio: &JsPortfolio,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let as_of = parse_iso_date(&js_string(&as_of, "asOf")?)?;
        let decomposition = self
            .inner
            .analyze_systematic(&portfolio.inner, market.inner(), as_of)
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
    /// date, a change names an unknown position, a resize quantity is non-finite
    /// or outside `[-100, 100]` for `Percentage`, scaled sensitivities overflow
    /// finite `f64`, or the analysis fails.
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
    /// @throws TypeError for a mistyped argument or FinstackError if the stresses are malformed,
    /// `asOf` is not an ISO date, `stresses` contains duplicate or unknown factor IDs,
    /// `beta * shift` is non-finite, or repricing or decomposition fails.
    /// Assignment-driven credit shocks require authorized issuer loadings under both Strict
    /// and Warn. Direct native hazard-rate shocks target curves without issuer matching.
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
    /// @throws TypeError for a mistyped argument or FinstackError if the stresses are malformed,
    /// `asOf` is not an ISO date, `stresses` contains duplicate or unknown factor IDs,
    /// `beta * shift` is non-finite, or repricing fails.
    /// Assignment-driven credit shocks require authorized issuer loadings under both Strict
    /// and Warn. Direct native hazard-rate shocks target curves without issuer matching.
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

/// Build a credit risk report from a risk decomposition and a credit factor model.
///
/// Rolls the decomposition's factor contributions up by credit-hierarchy
/// level. Returns the `CreditVolReport` with `reporting_currency`, `horizon_years`, `total`, `measure`, the `generic`
/// credit-factor contribution, `by_level` rollups, `idiosyncratic_total` and,
/// when requested, `by_position` rows. The hierarchy totals reconcile to
/// portfolio risk together with generic and idiosyncratic contributions,
/// including when position detail is omitted.
/// @param decomposition - `RiskDecomposition` object or JSON, e.g. the output of `models.factor.risk.decomposeFactors`.
/// @param model - `models.factor.credit.CreditFactorModel` handle whose hierarchy names the levels.
/// @param byPosition - `true` to include the per-position breakdown; `false` leaves `by_position` `null`.
/// @returns Signed contributions in the selected measure, in squared reporting currency for variance or reporting currency for volatility, VaR and expected shortfall.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `decomposition` is not a JSON
/// string or plain object or `byPosition` is not a boolean, and a
/// `FinstackError` (kind `validation`) if `decomposition` does not match the
/// `RiskDecomposition` schema, holds a duplicate factor contribution or a
/// factor absent from `model`'s hierarchy/covariance axis, references an
/// unreported factor in a position contribution, uses a coordinate other than
/// CDS spread basis points, or has incomplete or inconsistent residual
/// allocations. A calibrated model also requires exact factor order and a
/// known issuer for each residual source.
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
    keyed_result(&report)
}

/// Restore a credit risk report and check bucket, level and portfolio totals.
///
/// Generic, hierarchy-level and idiosyncratic allocations must account for
/// the entire portfolio, including when `by_position` is null. If supplied,
/// position rows must reconcile separately to systematic and residual risk.
/// Portfolio and source totals are nonnegative for variance and volatility
/// and nonpositive for VaR and expected shortfall. A zero horizon requires
/// zero risk. A source with zero risk has only zero allocations.
/// @param report - CreditVolReport object or JSON text with signed contributions in its stated risk measure, reporting currency and horizon.
/// @returns The verified credit report with the supplied level and position detail.
/// @throws A TypeError with kind invalid_type for unsupported inputs, or a FinstackError with kind validation if decoding fails, identifiers repeat, bucket paths are invalid or contributions violate sign, horizon or reconciliation requirements.
#[wasm_bindgen(js_name = validateCreditVolReport, unchecked_return_type = "CreditVolReport")]
pub fn validate_credit_vol_report(
    #[wasm_bindgen(unchecked_param_type = "CreditVolReport | string")] report: JsValue,
) -> Result<JsValue, JsValue> {
    let report: fm::CreditVolReport = from_js_json(&report, "report")?;
    keyed_result(&report)
}
