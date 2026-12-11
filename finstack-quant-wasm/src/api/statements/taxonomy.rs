//! Free-function twins of the Python `Taxonomy` static methods.
//!
//! A WASM taxonomy is a plain object of the schema-generated `Taxonomy`
//! type, so loading a bundled variant and listing the variants are
//! functions; `ModelBuilder.taxonomy` takes the object.

use crate::utils::input::js_string;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::taxonomy::Taxonomy;
use wasm_bindgen::prelude::*;

/// Load a bundled standard line-item taxonomy.
///
/// Free-function twin of Python `Taxonomy.load` (Rust `Taxonomy::load`).
/// Each item states the statement it is reported on, whether it is a flow
/// or a balance, the labels borrowers report it under, and, where the item
/// is an accounting identity over other items, the formula that derives it.
/// @param id - Variant identifier, one of `taxonomyBuiltinIds()`, e.g. `"corporate"`. Matched exactly.
/// @returns `Taxonomy` plain object with its `id`, `schema_version` and `items`.
///
/// # Errors
///
/// Throws with kind `not_found` if `id` is not a bundled variant (the message
/// lists them), and a `TypeError` with kind `invalid_type` if `id` is not a
/// string.
#[wasm_bindgen(js_name = taxonomyLoad, unchecked_return_type = "generated.statements.Taxonomy")]
pub fn taxonomy_load(
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
) -> Result<JsValue, JsValue> {
    let id = js_string(&id, "id")?;
    to_js_value(&Taxonomy::load(&id).map_err(to_js_err)?)
}

/// List the bundled taxonomy variants.
///
/// Free-function twin of Python `Taxonomy.builtin_ids` (Rust
/// `Taxonomy::builtin_ids`).
/// @returns Variant identifiers accepted by `taxonomyLoad`, e.g. `["corporate"]`.
///
/// # Errors
///
/// Throws with kind `internal` if the list cannot be converted to a
/// JavaScript array.
#[wasm_bindgen(js_name = taxonomyBuiltinIds, unchecked_return_type = "string[]")]
pub fn taxonomy_builtin_ids() -> Result<JsValue, JsValue> {
    to_js_value(&Taxonomy::builtin_ids().collect::<Vec<_>>())
}
