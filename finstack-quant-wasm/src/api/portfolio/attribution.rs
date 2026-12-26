//! WASM bindings for portfolio P&L attribution.

use super::JsPortfolio;
use crate::api::attribution::PnlReportDetails;
use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::{
    invalid_type, is_plain_object, js_f64, js_object_prop, js_string, opt_json_text,
};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_attribution::PnlBucketShare;
use finstack_quant_portfolio::attribution::{PortfolioAttribution, ReconciliationReport};
use finstack_quant_portfolio::types::PositionId;
use indexmap::IndexMap;
use wasm_bindgen::prelude::*;

/// Attribute portfolio P&L between two market snapshots.
///
/// Returns the `PortfolioAttribution`: base-currency `total_pnl`, one bucket
/// per factor (`carry`, `rates_curves_pnl`, `credit_curves_pnl`, `fx_pnl`,
/// `vol_pnl`, ..., `residual`) and the per-position `by_position` detail.
/// @param portfolio - Built portfolio whose positions are attributed.
/// @param marketT0 - `core.MarketContext` handle for the opening snapshot.
/// @param marketT1 - `core.MarketContext` handle for the closing snapshot.
/// @param asOfT0 - ISO-8601 date of the opening snapshot.
/// @param asOfT1 - ISO-8601 date of the closing snapshot.
/// @param method - `AttributionMethod` wire value: a unit variant name such as `"parallel"` or `"metrics_based"`, an object such as `{ waterfall: ["carry", "rates_curves"] }`, or the same value as JSON text.
/// @param config - Optional `FinstackConfig` as a plain object or JSON text (`rounding` with its two scale policies is required; `tolerances` and `extensions` are optional); omit for the Rust default configuration.
/// @returns The `PortfolioAttribution`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) for a mistyped argument, and a
/// `FinstackError` if a date is not an ISO date or `method` / `config` is
/// malformed (kind `validation`), a required FX rate or market datum is
/// missing (kind `not_found`), or a position valuation or attribution fails.
#[wasm_bindgen(js_name = attributePortfolioPnl, unchecked_return_type = "PortfolioAttribution")]
pub fn attribute_portfolio_pnl(
    portfolio: &JsPortfolio,
    #[wasm_bindgen(js_name = "marketT0")] market_t0: &JsMarketContext,
    #[wasm_bindgen(js_name = "marketT1")] market_t1: &JsMarketContext,
    #[wasm_bindgen(js_name = "asOfT0", unchecked_param_type = "string")] as_of_t0: JsValue,
    #[wasm_bindgen(js_name = "asOfT1", unchecked_param_type = "string")] as_of_t1: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.attribution.AttributionMethod | string")]
    method: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.core.FinstackConfig | string | null"
    )]
    config: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let attribution = portfolio_pnl(
        portfolio,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
        method,
        config.as_ref(),
    )?;
    to_js_value(&attribution)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PortfolioPnlReport<'a> {
    attribution: &'a PortfolioAttribution,
    explain: String,
    reconciliation: ReconciliationReport,
    buckets: Vec<PnlBucketShare>,
    position_details: IndexMap<&'a PositionId, PnlReportDetails>,
}

/// Attribute portfolio P&L and project its report.
///
/// The attribution is the one `attributePortfolioPnl` returns for the same
/// arguments and `options.config`. The explanation, reconciliation and bucket
/// shares come from that native result. Position details contain the
/// explanation, residual verdict and bucket shares for each position, keyed by
/// its identifier in the attribution.
///
/// @param portfolio - Built portfolio whose positions are attributed.
/// @param marketT0 - Market handle supplying opening prices, curves, fixings and FX.
/// @param marketT1 - Market handle supplying closing prices, curves, fixings and FX.
/// @param asOfT0 - ISO-8601 date of the opening snapshot.
/// @param asOfT1 - ISO-8601 date of the closing snapshot.
/// @param method - Attribution method wire value, such as `"parallel"` or `{ waterfall: ["carry", "rates_curves"] }`, or the equivalent JSON text.
/// @param options - Report options: `reconciliationTolerance`, the maximum absolute reconciliation gap in base-currency units (required, finite), and an optional `config`, a `FinstackConfig` as a plain object or JSON text (omit for the Rust default configuration).
/// @returns The attribution, explanation, reconciliation, bucket shares and reporting details keyed by position.
/// @throws TypeError for a mistyped argument (including `options` that is not an object or a missing `reconciliationTolerance`), or FinstackError for an invalid date, method or config, missing pricing or FX inputs, calculation failure, or an unserializable result.
#[wasm_bindgen(
    js_name = attributePortfolioPnlWithReport,
    unchecked_return_type = "{ attribution: PortfolioAttribution; explain: string; reconciliation: ReconciliationReport; buckets: PnlBucketShare[]; positionDetails: Record<string, { explain: string; residualWithinTolerance: boolean; buckets: PnlBucketShare[] }> }"
)]
pub fn attribute_portfolio_pnl_with_report(
    portfolio: &JsPortfolio,
    #[wasm_bindgen(js_name = "marketT0")] market_t0: &JsMarketContext,
    #[wasm_bindgen(js_name = "marketT1")] market_t1: &JsMarketContext,
    #[wasm_bindgen(js_name = "asOfT0", unchecked_param_type = "string")] as_of_t0: JsValue,
    #[wasm_bindgen(js_name = "asOfT1", unchecked_param_type = "string")] as_of_t1: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.attribution.AttributionMethod | string")]
    method: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "{ reconciliationTolerance: number; config?: generated.core.FinstackConfig | string | null }"
    )]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    if !is_plain_object(&options) {
        return Err(invalid_type(
            "options",
            "expected an object with reconciliationTolerance",
        ));
    }
    let options = js_sys::Object::from(options);
    let tolerance = js_f64(
        &js_object_prop(&options, "reconciliationTolerance")?,
        "reconciliationTolerance",
    )?;
    let config = js_object_prop(&options, "config")?;
    let attribution = portfolio_pnl(
        portfolio,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
        method,
        (!config.is_undefined()).then_some(&config),
    )?;
    let js = to_js_value(&PortfolioPnlReport {
        attribution: &attribution,
        explain: attribution.explain(),
        reconciliation: attribution.reconciliation_check(tolerance),
        buckets: attribution.pct_of_total_by_bucket(),
        position_details: attribution
            .by_position
            .iter()
            .map(|(id, pnl)| (id, pnl.into()))
            .collect(),
    })?;
    // A residual NaN (buckets that cannot be summed) stays a number.
    crate::utils::restore_non_finite_at::<ReconciliationReport>(&js, "reconciliation")?;
    Ok(js)
}

fn portfolio_pnl(
    portfolio: &JsPortfolio,
    market_t0: &JsMarketContext,
    market_t1: &JsMarketContext,
    as_of_t0: JsValue,
    as_of_t1: JsValue,
    method: JsValue,
    config: Option<&JsValue>,
) -> Result<PortfolioAttribution, JsValue> {
    let as_of_t0 = crate::utils::parse_iso_date(&js_string(&as_of_t0, "asOfT0")?)?;
    let as_of_t1 = crate::utils::parse_iso_date(&js_string(&as_of_t1, "asOfT1")?)?;
    // `js_wire`, not `from_js_json`: the unit variants are bare wire strings
    // (`"parallel"`), which `from_js_json` would parse as JSON text.
    let method: finstack_quant_attribution::AttributionMethod =
        crate::utils::wire::js_wire(&method, "method")?;
    let config: finstack_quant_core::config::FinstackConfig = match opt_json_text(config, "config")?
    {
        Some(text) => serde_json::from_str(&text).map_err(to_js_err)?,
        None => finstack_quant_core::config::FinstackConfig::default(),
    };
    finstack_quant_portfolio::attribution::attribute_portfolio_pnl(
        &portfolio.inner,
        market_t0.inner(),
        market_t1.inner(),
        as_of_t0,
        as_of_t1,
        &config,
        method,
    )
    .map_err(to_js_err)
}
