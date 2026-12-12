//! Free-function twins of the Python `SourceTable` methods.
//!
//! A WASM source table and source mapping are plain objects of the
//! schema-generated `SourceTable` and `SourceMapping` types;
//! `ModelBuilder.importMapped` takes both.

use crate::utils::input::{from_js_json, js_string, js_string_seq};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::source::SourceTable;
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
/// @param other - `SourceTable` whose sections follow, in order (object or JSON). Its section ids must differ from `table`'s, ignoring case, punctuation and spacing.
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
