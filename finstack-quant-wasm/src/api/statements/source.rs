//! Free-function twins of the Python `SourceTable` and `SourceMapping`
//! methods.
//!
//! A WASM source table and source mapping are plain objects of the
//! schema-generated `SourceTable` and `SourceMapping` types;
//! `ModelBuilder.importMapped` takes both.

use crate::utils::input::{from_js_json, js_string, js_string_seq};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use wasm_bindgen::prelude::*;

/// Build a one-section source table from rows already split into cells.
///
/// Free-function twin of Python `SourceTable.from_rows` (Rust
/// `SourceTable::from_rows`). Structural only: no label is interpreted and no
/// header is read as a period. A numeric frame, such as a parsed CSV, enters
/// through this function.
/// @param section - Identifier of the table, e.g. `"income"`, with at least one letter or digit. Part of each row's identity in a `SourceMapping` and of its node id.
/// @param headers - Header of each value column, as reported, e.g. `"FY2024"`. A header that is blank or repeats is named by its position in a `SourceMapping`.
/// @param rows - One `[label, cells]` pair per row, in reported order. `cells` has one entry per header, in the document's own units and signs; `null` is a missing observation and `0` a known zero.
/// @returns `SourceTable` plain object with the one section.
///
/// # Errors
///
/// Throws with kind `validation` if the section has no letter or digit,
/// there is no header, a row's cell count differs from the header count or a
/// cell is not finite, and a `TypeError` with kind `invalid_type` if an
/// argument has the wrong shape.
#[wasm_bindgen(js_name = sourceTableFromRows, unchecked_return_type = "generated.statements.SourceTable")]
pub fn source_table_from_rows(
    #[wasm_bindgen(unchecked_param_type = "string")] section: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] headers: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Array<[string, Array<number | null>]>")] rows: JsValue,
) -> Result<JsValue, JsValue> {
    let section = js_string(&section, "section")?;
    let headers = js_string_seq(&headers, "headers")?;
    let rows: Vec<(String, Vec<Option<f64>>)> = from_js_json(&rows, "rows")?;
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    let rows: Vec<(&str, Vec<Option<f64>>)> = rows
        .iter()
        .map(|(label, cells)| (label.as_str(), cells.clone()))
        .collect();
    to_js_value(&SourceTable::from_rows(&section, &headers, &rows).map_err(to_js_err)?)
}

/// Read the pipe tables of a markdown document, as a document parser emits
/// them.
///
/// Free-function twin of Python `SourceTable.from_markdown` (Rust
/// `SourceTable::from_markdown`). Structural only: every cell is kept as
/// text, and no number, period, scale or sign is read here. A `SourceMapping`
/// gives the cells their meaning when `ModelBuilder.importMapped` applies it.
///
/// Each table with at least one value column is a section; the first column
/// holds the labels. A section's id is the nearest heading above its table
/// since the table before it (a `#` heading or a line that is wholly bold). A
/// table with no such heading, or whose heading an earlier section already
/// took, is `table_<n>`, counting sections from 1. Cell text loses its
/// emphasis marks, backslash escapes and line breaks; an empty cell is
/// `null`. A row with nothing in any cell is dropped; a row with a label and
/// no figures is kept and needs no mapping entry.
/// @param text - Markdown text holding one or more pipe tables: a header row, a delimiter row (`| --- | ---: |`), then one row per line. Pipes at the edges are optional and a literal pipe is written `\|`.
/// @returns `SourceTable` plain object with one section per table and text cells.
///
/// # Errors
///
/// Throws with kind `validation` if the cell count of a row or of a
/// delimiter row differs from its table's header (the error names the line)
/// or the text holds no table with a value column, and a `TypeError` with kind `invalid_type` if `text` is
/// not a string.
#[wasm_bindgen(js_name = sourceTableFromMarkdown, unchecked_return_type = "generated.statements.SourceTable")]
pub fn source_table_from_markdown(
    #[wasm_bindgen(unchecked_param_type = "string")] text: JsValue,
) -> Result<JsValue, JsValue> {
    let text = js_string(&text, "text")?;
    to_js_value(&SourceTable::from_markdown(&text).map_err(to_js_err)?)
}

/// A source table followed by the sections of another.
///
/// Free-function twin of Python `SourceTable.append` (Rust
/// `SourceTable::append`). Use it to combine the statements of one document
/// into the one table an import takes. Neither input changes.
/// @param table - `SourceTable` whose sections come first (object or JSON).
/// @param other - `SourceTable` whose sections follow, in order (object or JSON). Its section ids must differ from `table`'s, ignoring case and with punctuation read as a space.
/// @returns The combined `SourceTable` plain object.
///
/// # Errors
///
/// Throws with kind `validation` if either table is malformed or both have a
/// section of the same id.
#[wasm_bindgen(js_name = sourceTableAppend, unchecked_return_type = "generated.statements.SourceTable")]
pub fn source_table_append(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceTable | string")]
    table: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceTable | string")]
    other: JsValue,
) -> Result<JsValue, JsValue> {
    let table: SourceTable = from_js_json(&table, "table")?;
    let other: SourceTable = from_js_json(&other, "other")?;
    table.validate().map_err(to_js_err)?;
    other.validate().map_err(to_js_err)?;
    to_js_value(&table.append(other).map_err(to_js_err)?)
}

/// Compare a saved mapping with a table, such as the next period's document.
///
/// Free-function twin of Python `SourceMapping.diff` (Rust
/// `SourceMapping::diff`). Nothing is imported. Rows and columns are matched
/// exactly as `ModelBuilder.importMapped` matches them: a row by section,
/// label and occurrence, a column by position or header, ignoring case
/// and with punctuation read as a space. A position entry that states a
/// header matches only a column with that header. Each entry of the result is a coverage problem
/// that import would reject, and a result with no entry means that import
/// would raise none. No cell is read and no taxonomy is consulted, so a
/// number that does not parse or a target that is not an item is not
/// reported here, and neither is what follows from a gone row, such as a
/// total row that still names it in `total_of`.
///
/// A renamed row is one gone row and one new row; `taxonomySuggest` on the
/// same table proposes an item for the new one.
/// @param mapping - `SourceMapping` saved for the borrower (object or JSON).
/// @param source - `SourceTable` to compare with (object or JSON). A row or column with no cell at all (a heading row, a spacer column) is never new.
/// @returns `MappingDiff` plain object with `new_rows`, `gone_rows`, `new_columns`, `gone_columns` and `gone_sections`; a list with nothing in it is left out, so a mapping that covers the table exactly gives `{}`.
///
/// # Errors
///
/// Throws with kind `validation` if either argument is malformed or two
/// sections of the table would go by one name under the mapping.
///
/// @example
/// ```typescript
/// import { statements } from "finstack-quant-wasm";
///
/// const mapping = {
///   taxonomy: "corporate",
///   columns: [{ header: "Q2 2025", period: "2025Q2" }],
///   rows: [{ source: "Revenue", section: "income", to: "revenue" }],
/// };
/// const nextQuarter = statements.sourceTableFromRows("income", ["Q3 2025"], [["Revenue", [1300]]]);
/// const diff = statements.sourceMappingDiff(mapping, nextQuarter);
/// console.log(diff.new_columns?.[0].header, diff.gone_columns?.[0].header); // "Q3 2025" "Q2 2025"
/// ```
#[wasm_bindgen(js_name = sourceMappingDiff, unchecked_return_type = "generated.statements.MappingDiff")]
pub fn source_mapping_diff(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceMapping | string")]
    mapping: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceTable | string")]
    source: JsValue,
) -> Result<JsValue, JsValue> {
    let mapping: SourceMapping = from_js_json(&mapping, "mapping")?;
    let source: SourceTable = from_js_json(&source, "source")?;
    to_js_value(&mapping.diff(&source).map_err(to_js_err)?)
}

/// Write a mapping's rows from the taxonomy's suggestions and the decisions on them.
///
/// Free-function twin of Python `SourceMapping.from_suggestions` (Rust
/// `SourceMapping::from_suggestions`). Each suggestion becomes one row, named
/// by its label, its section (the short name `mapping.sections` gives it,
/// else the section id) and occurrence. An `exact` suggestion keeps its
/// item; the decision for the row's label is then laid over it. Setting any
/// of `to`, `kind` and `ignore` replaces the suggested target. No sign,
/// scale or total is proposed: those come only from the decisions.
/// @param mapping - `SourceMapping` header (object or JSON) with taxonomy, scale, currency, sections and columns, and an empty `rows`.
/// @param suggestions - `RowSuggestion` list returned by `taxonomySuggest` for the table.
/// @param decisions - Object keyed by source label (case and punctuation ignored) of `RowDecision` objects; one decision applies to every row with that label.
/// @returns `SourceMapping` plain object with one row per suggestion, in table order.
/// @throws Error with kind `validation` if `mapping` already has rows, a decision names a label no suggestion has, or the written mapping fails validation (such as a ranked row without a decision).
#[wasm_bindgen(js_name = sourceMappingFromSuggestions, unchecked_return_type = "generated.statements.SourceMapping")]
pub fn source_mapping_from_suggestions(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceMapping | string")]
    mapping: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly generated.statements.RowSuggestion[]")]
    suggestions: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Record<string, generated.statements.RowDecision>")]
    decisions: JsValue,
) -> Result<JsValue, JsValue> {
    let mapping: SourceMapping = from_js_json(&mapping, "mapping")?;
    let suggestions: Vec<finstack_quant_statements::source::RowSuggestion> =
        from_js_json(&suggestions, "suggestions")?;
    let decisions: indexmap::IndexMap<String, finstack_quant_statements::source::RowDecision> =
        from_js_json(&decisions, "decisions")?;
    to_js_value(
        &SourceMapping::from_suggestions(mapping, &suggestions, &decisions).map_err(to_js_err)?,
    )
}

/// Export a source table's layout: one row per section.
///
/// Free-function twin of Python `SourceTable.to_arrow` / `to_pandas` (Rust
/// `SourceTable::to_table`).
/// @param source - `SourceTable` plain object or JSON, e.g. from `sourceTableFromMarkdown`.
/// @returns `TableEnvelope` with columns `section` (id), `columns` (headers joined by `", "`) and `rows` (row count).
///
/// # Errors
///
/// Throws with kind `validation` if `source` does not match the `SourceTable` schema.
#[wasm_bindgen(js_name = sourceTableTable, unchecked_return_type = "TableEnvelope")]
pub fn source_table_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceTable | string")]
    source: JsValue,
) -> Result<JsValue, JsValue> {
    let source: SourceTable = from_js_json(&source, "source")?;
    crate::utils::to_js_table_numeric(&source.to_table().map_err(to_js_err)?)
}

/// Export a mapping diff as one row per change.
///
/// Free-function twin of Python `MappingDiff.to_arrow` / `to_pandas` (Rust
/// `MappingDiff::to_table`).
/// @param diff - `MappingDiff` plain object or JSON returned by `sourceMappingDiff`.
/// @returns `TableEnvelope` with columns `change` (`"new column"`, `"column gone"`, `"new row"`, `"row gone"` or `"section gone"`), `label`, `section` (null for a column entry covering every section) and `was` (a gone row's item, kind or `"ignored: <reason>"`).
///
/// # Errors
///
/// Throws with kind `validation` if `diff` does not match the `MappingDiff` schema.
#[wasm_bindgen(js_name = mappingDiffTable, unchecked_return_type = "TableEnvelope")]
pub fn mapping_diff_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.MappingDiff | string")]
    diff: JsValue,
) -> Result<JsValue, JsValue> {
    let diff: finstack_quant_statements::source::MappingDiff = from_js_json(&diff, "diff")?;
    crate::utils::to_js_table_numeric(&diff.to_table().map_err(to_js_err)?)
}
