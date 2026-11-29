//! Registry-backed JSON Schemas for the valuations wire format.
//!
//! The instrument envelope, the per-type instrument schemas, the valuation
//! result schema, and their compiled validators all route through the single
//! process-wide cache in `finstack_quant::schema`, so a WASM instance never
//! compiles or pins duplicate copies of the valuations schemas. Each accessor
//! returns the schema document as a plain object; the Python
//! `finstack_quant.valuations.schema` accessors return the same document as
//! JSON text.

use finstack_quant::schema;
use wasm_bindgen::prelude::*;

/// Canonical instrument type discriminators, in registry order.
/// @returns Every `type` tag accepted by the instrument envelope, e.g. `"bond"`, `"interest_rate_swap"`.
#[wasm_bindgen(js_name = instrumentTypes)]
pub fn instrument_types() -> Vec<String> {
    schema::instrument_types()
        .iter()
        .map(|tag| (*tag).to_string())
        .collect()
}
