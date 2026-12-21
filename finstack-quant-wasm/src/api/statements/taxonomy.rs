//! Free-function twins of the Python `Taxonomy` static methods.
//!
//! A WASM taxonomy is a plain object of the schema-generated `Taxonomy`
//! type, so loading a bundled variant, listing the variants, proposing
//! items for a table and adding aliases are functions;
//! `ModelBuilder.taxonomy` takes the object.

use crate::utils::input::{from_js_json, js_string};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::source::SourceTable;
use finstack_quant_statements::taxonomy::Taxonomy;
use indexmap::IndexMap;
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

/// Propose a standard item for each row of a reported table.
///
/// Free-function twin of Python `Taxonomy.suggest` (Rust
/// `Taxonomy::suggest`). A label is compared with every item's aliases, name
/// and id as sets of words: case, punctuation and footnote marks are
/// dropped, common abbreviations are written out (`D&A`, `SG&A`, `PP&E`,
/// `Rev.`), connecting words are dropped and plurals made singular, so
/// `"Revenues, net"` is `"net revenue"`. The score of an item is the share
/// of the distinct words of the label and of its closest alias that both
/// have.
///
/// Nothing is applied, and no sign, scale, period or total is proposed: the
/// analyst or agent who writes the `SourceMapping` states those, and
/// `taxonomyChecks` judges the result.
///
/// Each entry's `status` is `"exact"` when the label names exactly one item
/// and no earlier row of the table does (`to` is that item); `"repeated"`
/// when it names an item an earlier row already names, where mapping both
/// rows would add them together; `"ranked"` when it only shares words with
/// items, or names more than one; and `"none"` when no item shares enough
/// words. `candidates` lists at most three items, best first, with a `score`
/// from `0.5` to `1` (`1` means the same words) and the `alias` that scored;
/// equal scores are in taxonomy order.
/// @param taxonomy - `Taxonomy` whose items are proposed (object or JSON), e.g. from `taxonomyLoad` or `taxonomyWithAliases`.
/// @param source - `SourceTable` holding the reported document (object or JSON). Each row that holds a cell gets one entry, in table order; a row with no cell at all (a heading row) gets none.
/// @returns One `RowSuggestion` per row, carrying the `source`, `section` and `occurrence` a mapping row names the row by.
///
/// # Errors
///
/// Throws with kind `validation` if either argument is malformed.
///
/// @example
/// ```typescript
/// import { statements } from "finstack-quant-wasm";
///
/// const source = statements.sourceTableFromRows("income", ["FY2024"], [
///   ["Revenues, net", [1200]],
///   ["Adjusted EBITDA", [300]],
/// ]);
/// const rows = statements.taxonomySuggest(statements.taxonomyLoad("corporate"), source);
/// console.log(rows[0].to, rows[1].status); // "revenue" "ranked"
/// ```
#[wasm_bindgen(js_name = taxonomySuggest, unchecked_return_type = "generated.statements.RowSuggestion[]")]
pub fn taxonomy_suggest(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.Taxonomy | string")]
    taxonomy: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceTable | string")]
    source: JsValue,
) -> Result<JsValue, JsValue> {
    let taxonomy: Taxonomy = from_js_json(&taxonomy, "taxonomy")?;
    let source: SourceTable = from_js_json(&source, "source")?;
    taxonomy.validate().map_err(to_js_err)?;
    source.validate().map_err(to_js_err)?;
    to_js_value(&taxonomy.suggest(&source))
}

/// Return a taxonomy with a firm's extra aliases added to its items.
///
/// Free-function twin of Python `Taxonomy.with_aliases` (Rust
/// `Taxonomy::with_aliases`). Aliases feed `taxonomySuggest`, so the labels
/// one borrower's confirmed mapping used can be proposed for the next
/// borrower. The variant id, the items and their derivations do not change,
/// so the result stands in for the original wherever a mapping names it. The
/// input is not modified, and storing the aliases is the caller's job.
/// @param taxonomy - `Taxonomy` to add to (object or JSON).
/// @param aliases - Item id to the labels to add, as a borrower writes them, e.g. `{ revenue: ["Fee income"] }`. A label the item already has, ignoring case and with punctuation read as a space, is skipped, so adding the same aliases twice changes nothing.
/// @returns A new `Taxonomy` plain object with the labels added.
///
/// # Errors
///
/// Throws with kind `validation` if an id is not an item of the taxonomy, a
/// label is blank, a label is already an alias of another item, or either
/// argument is malformed.
#[wasm_bindgen(js_name = taxonomyWithAliases, unchecked_return_type = "generated.statements.Taxonomy")]
pub fn taxonomy_with_aliases(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.Taxonomy | string")]
    taxonomy: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Record<string, string[]>")] aliases: JsValue,
) -> Result<JsValue, JsValue> {
    let taxonomy: Taxonomy = from_js_json(&taxonomy, "taxonomy")?;
    let aliases: IndexMap<String, Vec<String>> = from_js_json(&aliases, "aliases")?;
    taxonomy.validate().map_err(to_js_err)?;
    to_js_value(&taxonomy.with_aliases(&aliases).map_err(to_js_err)?)
}

/// Tabulate the suggestions of `taxonomySuggest`: one row per entry.
///
/// Free-function twin of Python `suggestions_table` (Rust
/// `source::suggestions_table`).
/// @param rows - `RowSuggestion[]` returned by `taxonomySuggest` (array or JSON).
/// @returns `TableEnvelope` with columns `section`, `source`, `occurrence`, `row`, `status`, `to` (null unless `exact`), `candidates` (candidate item ids best first, joined by `", "`) and `score` and `alias` of the best candidate (null without one).
/// @throws Error with kind `validation` if `rows` is not an array of suggestions.
/// @example
/// ```typescript
/// import { statements } from "finstack-quant-wasm";
/// const source = statements.sourceTableFromRows("income", ["FY2024"], [["Revenues, net", [1200]]]);
/// const rows = statements.taxonomySuggest(statements.taxonomyLoad("corporate"), source);
/// const table = statements.suggestionsTable(rows);
/// console.log(table.columns.map((column) => column.name)[0]); // "section"
/// ```
#[wasm_bindgen(js_name = suggestionsTable, unchecked_return_type = "TableEnvelope")]
pub fn suggestions_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.RowSuggestion[] | string")]
    rows: JsValue,
) -> Result<JsValue, JsValue> {
    let rows: Vec<finstack_quant_statements::source::RowSuggestion> = from_js_json(&rows, "rows")?;
    crate::utils::to_js_table_numeric(
        &finstack_quant_statements::source::suggestions_table(&rows).map_err(to_js_err)?,
    )
}
