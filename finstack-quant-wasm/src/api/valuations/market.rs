//! Market convention registry.
//!
//! [`JsConventionRegistry`] reads the process-global Rust
//! `ConventionRegistry` (embedded convention data). Each lookup returns the
//! convention record as a plain object typed by the schema-generated
//! TypeScript types.

use crate::utils::input::{js_currency, js_opt_string, js_string};
use crate::utils::wire::{js_date, js_wire};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::market::conventions::ConventionRegistry;
use finstack_quant_valuations::market::conventions::ids::{
    CdsConventionKey, InflationSwapConventionId, IrFutureContractId, SwaptionConventionId,
    XccyConventionId,
};
use wasm_bindgen::prelude::*;

fn registry() -> Result<&'static ConventionRegistry, JsValue> {
    ConventionRegistry::try_global().map_err(to_js_err)
}

/// Handle on the process-global market convention registry.
///
/// The registry holds the embedded rate-index, CDS, swaption, inflation-swap,
/// interest-rate future and cross-currency conventions that the instrument
/// constructors resolve by identifier.
///
/// @example
/// ```typescript
/// import init, { valuations } from "finstack-quant-wasm";
/// await init();
/// const registry = new valuations.market.ConventionRegistry();
/// console.log(registry.requireRateIndex("USD-SOFR-OIS").currency);
/// registry.free();
/// ```
#[wasm_bindgen(js_name = ConventionRegistry)]
pub struct JsConventionRegistry;

#[wasm_bindgen(js_class = ConventionRegistry)]
impl JsConventionRegistry {
    /// Open the process-global convention registry.
    /// @returns A handle on the registry; every handle reads the same embedded data.
    /// @throws Error - Throws with kind `validation` if the embedded convention data fails to load (does not occur for a released build).
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<JsConventionRegistry, JsValue> {
        registry()?;
        Ok(Self)
    }

    /// Conventions of a rate index (mirrors Rust `ConventionRegistry::require_rate_index`).
    /// @param id - Rate index identifier, e.g. `"USD-SOFR-OIS"`.
    /// @returns `RateIndexConventions` plain object: currency, kind, tenor, day count, payment and reset lags, calendar and fixed-leg defaults.
    /// @throws Error - Throws with kind `not_found` if `id` has no registered conventions, and kind `invalid_type` if it is not a string.
    #[wasm_bindgen(js_name = requireRateIndex, unchecked_return_type = "generated.valuations.RateIndexConventions")]
    pub fn require_rate_index(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = finstack_quant_core::types::IndexId::new(js_string(&id, "id")?);
        to_js_value(registry()?.require_rate_index(&id).map_err(to_js_err)?)
    }

    /// CDS conventions for a currency and documentation clause (mirrors Rust `ConventionRegistry::resolve_cds`).
    /// @param currency - ISO-4217 currency code of the contract, e.g. `"USD"`.
    /// @param docClause - Documentation clause: `cr14`, `mr14`, `mm14`, `xr14`, `isda_na`, `isda_eu`, `isda_as`, `isda_au`, `isda_nz`, or `custom`.
    /// @returns `CdsConventionSpec` plain object: convention family, calendar, day count, business-day convention, stub rule, settlement lag and frequency.
    /// @throws Error - Throws with kind `validation` if `currency` or `docClause` is not recognized, kind `not_found` if the pair has no registered conventions, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = resolveCds, unchecked_return_type = "generated.valuations.CdsConventionSpec")]
    pub fn resolve_cds(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(
            js_name = "docClause",
            unchecked_param_type = "generated.valuations.CdsDocClause"
        )]
        doc_clause: JsValue,
    ) -> Result<JsValue, JsValue> {
        let key = CdsConventionKey {
            currency: js_currency(&currency, "currency")?,
            doc_clause: js_wire(&doc_clause, "docClause")?,
        };
        to_js_value(registry()?.resolve_cds(&key).map_err(to_js_err)?)
    }

    /// Conventions of a swaption market (mirrors Rust `ConventionRegistry::require_swaption`).
    /// @param id - Swaption convention identifier, e.g. `"USD"`.
    /// @returns `SwaptionConventions` plain object: calendar, settlement lag, business-day convention and the underlying swap's fixed-leg and floating-index conventions.
    /// @throws Error - Throws with kind `not_found` if `id` has no registered conventions, and kind `invalid_type` if it is not a string.
    #[wasm_bindgen(js_name = requireSwaption, unchecked_return_type = "generated.valuations.SwaptionConventions")]
    pub fn require_swaption(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = SwaptionConventionId::new(js_string(&id, "id")?);
        to_js_value(registry()?.require_swaption(&id).map_err(to_js_err)?)
    }

    /// Conventions of an inflation-swap market (mirrors Rust `ConventionRegistry::require_inflation_swap`).
    /// @param id - Inflation-swap convention identifier, e.g. `"USD-CPI"`.
    /// @returns `InflationSwapConventions` plain object: calendar, settlement lag, business-day convention, day count, inflation lag and interpolation.
    /// @throws Error - Throws with kind `not_found` if `id` has no registered conventions, and kind `invalid_type` if it is not a string.
    #[wasm_bindgen(js_name = requireInflationSwap, unchecked_return_type = "generated.valuations.InflationSwapConventions")]
    pub fn require_inflation_swap(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = InflationSwapConventionId::new(js_string(&id, "id")?);
        to_js_value(registry()?.require_inflation_swap(&id).map_err(to_js_err)?)
    }

    /// Conventions of an interest-rate future contract (mirrors Rust `ConventionRegistry::require_ir_future`).
    /// @param id - Contract identifier, e.g. `"CME:SR3"`.
    /// @returns `IrFutureConventions` plain object: index, compounding, reference period, calendar, face value, tick size and tick value.
    /// @throws Error - Throws with kind `not_found` if `id` has no registered conventions, and kind `invalid_type` if it is not a string.
    #[wasm_bindgen(js_name = requireIrFuture, unchecked_return_type = "generated.valuations.IrFutureConventions")]
    pub fn require_ir_future(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = IrFutureContractId::new(js_string(&id, "id")?);
        to_js_value(registry()?.require_ir_future(&id).map_err(to_js_err)?)
    }

    /// Conventions of a cross-currency swap pair (mirrors Rust `ConventionRegistry::require_xccy`).
    /// @param id - Cross-currency convention identifier, e.g. `"EUR/USD-XCCY"`.
    /// @returns `XccyConventions` plain object: currencies, index identifiers, settlement lag, payment frequency, payment lag, day count, calendars and notional exchange.
    /// @throws Error - Throws with kind `not_found` if `id` has no registered conventions, and kind `invalid_type` if it is not a string.
    #[wasm_bindgen(js_name = requireXccy, unchecked_return_type = "generated.valuations.XccyConventions")]
    pub fn require_xccy(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = XccyConventionId::new(js_string(&id, "id")?);
        to_js_value(registry()?.require_xccy(&id).map_err(to_js_err)?)
    }

    /// Dated rate-index conventions effective on `governingDate` (mirrors Rust `ConventionRegistry::require_rate_index_on`).
    /// @param id - Exact case-sensitive rate-index identifier, e.g. `"USD-SOFR-OIS"`.
    /// @param governingDate - ISO-8601 trade, issue, or rule-application date.
    /// @returns `DatedConvention<RateIndexConventions>` plain object with effective window and convention record.
    /// @throws Error - Throws with kind `not_found` if `id` is unknown, kind `validation` if `governingDate` is malformed or no single entry covers it, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = requireRateIndexOn, unchecked_return_type = "DatedConvention<generated.valuations.RateIndexConventions>")]
    pub fn require_rate_index_on(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "governingDate", unchecked_param_type = "string")]
        governing_date: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = finstack_quant_core::types::IndexId::new(js_string(&id, "id")?);
        let date = js_date(&governing_date, "governingDate")?;
        to_js_value(
            registry()?
                .require_rate_index_on(&id, date)
                .map_err(to_js_err)?,
        )
    }

    /// Dated CDS conventions effective on `governingDate` (mirrors Rust `ConventionRegistry::resolve_cds_on`).
    /// @param currency - ISO-4217 currency code of the contract, e.g. `"USD"`.
    /// @param docClause - Documentation clause wire label (`cr14`, `mr14`, `mm14`, `xr14`, `isda_na`, `isda_eu`, `isda_as`, `isda_au`, `isda_nz`, or `custom`).
    /// @param governingDate - ISO-8601 trade, issue, or rule-application date.
    /// @returns `DatedConvention<CdsConventionSpec>` plain object with effective window and CDS conventions.
    /// @throws Error - Throws with kind `validation` if `currency`, `docClause`, or `governingDate` is invalid or no single entry covers it, kind `not_found` if the pair is unregistered, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = resolveCdsOn, unchecked_return_type = "DatedConvention<generated.valuations.CdsConventionSpec>")]
    pub fn resolve_cds_on(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(
            js_name = "docClause",
            unchecked_param_type = "generated.valuations.CdsDocClause"
        )]
        doc_clause: JsValue,
        #[wasm_bindgen(js_name = "governingDate", unchecked_param_type = "string")]
        governing_date: JsValue,
    ) -> Result<JsValue, JsValue> {
        let key = CdsConventionKey {
            currency: js_currency(&currency, "currency")?,
            doc_clause: js_wire(&doc_clause, "docClause")?,
        };
        let date = js_date(&governing_date, "governingDate")?;
        to_js_value(registry()?.resolve_cds_on(&key, date).map_err(to_js_err)?)
    }

    /// Dated swaption conventions effective on `governingDate` (mirrors Rust `ConventionRegistry::require_swaption_on`).
    /// @param id - Exact case-sensitive swaption convention identifier, e.g. `"USD"`.
    /// @param governingDate - ISO-8601 governing convention date.
    /// @returns `DatedConvention<SwaptionConventions>` plain object with effective window and swaption conventions.
    /// @throws Error - Throws with kind `not_found` if `id` is unknown, kind `validation` if `governingDate` is malformed or no single entry covers it, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = requireSwaptionOn, unchecked_return_type = "DatedConvention<generated.valuations.SwaptionConventions>")]
    pub fn require_swaption_on(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "governingDate", unchecked_param_type = "string")]
        governing_date: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = SwaptionConventionId::new(js_string(&id, "id")?);
        let date = js_date(&governing_date, "governingDate")?;
        to_js_value(
            registry()?
                .require_swaption_on(&id, date)
                .map_err(to_js_err)?,
        )
    }

    /// Dated inflation-swap conventions effective on `governingDate` (mirrors Rust `ConventionRegistry::require_inflation_swap_on`).
    /// @param id - Exact case-sensitive inflation-swap convention identifier, e.g. `"USD-CPI"`.
    /// @param governingDate - ISO-8601 governing convention date.
    /// @returns `DatedConvention<InflationSwapConventions>` plain object with effective window and inflation-swap conventions.
    /// @throws Error - Throws with kind `not_found` if `id` is unknown, kind `validation` if `governingDate` is malformed or no single entry covers it, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = requireInflationSwapOn, unchecked_return_type = "DatedConvention<generated.valuations.InflationSwapConventions>")]
    pub fn require_inflation_swap_on(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "governingDate", unchecked_param_type = "string")]
        governing_date: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = InflationSwapConventionId::new(js_string(&id, "id")?);
        let date = js_date(&governing_date, "governingDate")?;
        to_js_value(
            registry()?
                .require_inflation_swap_on(&id, date)
                .map_err(to_js_err)?,
        )
    }

    /// Dated interest-rate future conventions effective on `governingDate` (mirrors Rust `ConventionRegistry::require_ir_future_on`).
    /// @param id - Exact case-sensitive IR future contract identifier, e.g. `"CME:SR3"`.
    /// @param governingDate - ISO-8601 governing convention date.
    /// @returns `DatedConvention<IrFutureConventions>` plain object with effective window and IR future conventions.
    /// @throws Error - Throws with kind `not_found` if `id` is unknown, kind `validation` if `governingDate` is malformed or no single entry covers it, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = requireIrFutureOn, unchecked_return_type = "DatedConvention<generated.valuations.IrFutureConventions>")]
    pub fn require_ir_future_on(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "governingDate", unchecked_param_type = "string")]
        governing_date: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = IrFutureContractId::new(js_string(&id, "id")?);
        let date = js_date(&governing_date, "governingDate")?;
        to_js_value(
            registry()?
                .require_ir_future_on(&id, date)
                .map_err(to_js_err)?,
        )
    }

    /// Dated cross-currency swap conventions effective on `governingDate` (mirrors Rust `ConventionRegistry::require_xccy_on`).
    /// @param id - Exact case-sensitive cross-currency convention identifier, e.g. `"EUR/USD-XCCY"`.
    /// @param governingDate - ISO-8601 governing convention date.
    /// @returns `DatedConvention<XccyConventions>` plain object with effective window and cross-currency conventions.
    /// @throws Error - Throws with kind `not_found` if `id` is unknown, kind `validation` if `governingDate` is malformed or no single entry covers it, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = requireXccyOn, unchecked_return_type = "DatedConvention<generated.valuations.XccyConventions>")]
    pub fn require_xccy_on(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "governingDate", unchecked_param_type = "string")]
        governing_date: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = XccyConventionId::new(js_string(&id, "id")?);
        let date = js_date(&governing_date, "governingDate")?;
        to_js_value(registry()?.require_xccy_on(&id, date).map_err(to_js_err)?)
    }
}

/// Return the maintained liquid listed-derivatives coverage catalog.
///
/// The catalog maps stable CME, Eurex, Montréal, and SGX product families to
/// canonical Finstack instrument types and names residual model gaps. It is not
/// a live contract-month or liquidity feed.
/// @param exchange - Optional exact filter: `"cme"`, `"eurex"`, `"montreal"`, or `"sgx"`.
/// @returns Product-family coverage rows with instrument routes and official source URLs.
/// @throws Error - Throws with kind `invalid_type` if `exchange` is not a string, kind `validation` if `exchange` is unsupported or the embedded listed-product sidecar is invalid, or kind `internal` if rows cannot be converted to JavaScript.
#[wasm_bindgen(js_name = listedProductCatalog, unchecked_return_type = "ListedProductCoverage[]")]
pub fn listed_product_catalog(
    #[wasm_bindgen(unchecked_optional_param_type = "'cme' | 'eurex' | 'montreal' | 'sgx' | null")]
    exchange: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let exchange = js_opt_string(exchange.as_ref(), "exchange")?;
    let exchange = exchange
        .as_deref()
        .map(str::parse::<finstack_quant_valuations::market::listed::ListedExchange>)
        .transpose()
        .map_err(to_js_err)?;
    let rows = finstack_quant_valuations::market::listed::listed_product_catalog(exchange)
        .map_err(to_js_err)?;
    to_js_value(&rows)
}
