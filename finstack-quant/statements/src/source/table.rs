//! The reported document: sections, rows and cells.

use crate::error::{Error, Result};
use crate::taxonomy::fold_label;
use indexmap::IndexSet;
use serde::{Deserialize, Serialize};

/// A borrower's reported statements: one section per table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceTable {
    /// The tables of the document, in document order. Section ids are unique
    /// after [`fold_label`].
    pub sections: Vec<SourceSection>,
}

/// One reported table: column headers and labelled rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceSection {
    /// Identifier of the table within the document (for example `"income"`,
    /// or the heading above a markdown table). Part of a row's identity. A
    /// mapping may give it a shorter name.
    pub id: String,

    /// Header of each value column, as reported (for example `"FY2024"`). A
    /// parsed document may leave a header blank or repeat one; a mapping
    /// addresses such a column by its position.
    pub headers: Vec<String>,

    /// Rows in reported order.
    pub rows: Vec<SourceRow>,
}

/// One reported row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceRow {
    /// The borrower's label, as reported. A parsed document may leave it
    /// blank.
    pub label: String,

    /// One cell per header, in header order, in the document's own units and
    /// signs. `null` is an empty cell: a missing observation.
    pub cells: Vec<Option<SourceCell>>,
}

/// One reported cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum SourceCell {
    /// A figure a host has already read, from a numeric frame. A zero is a
    /// known zero.
    Number(f64),
    /// The cell as a parsed document writes it (`"(1,234)"`, `"12.3%"`,
    /// `"-"`). It is read when a mapping is applied, in the mapping's number
    /// format.
    Text(String),
}

impl SourceRow {
    /// Whether every cell of the row is empty, as in a heading row
    /// (`"Current assets"`).
    pub(crate) fn is_blank(&self) -> bool {
        self.cells.iter().all(cell_is_blank)
    }
}

/// Whether a cell holds nothing: no value, or text that is only spaces.
pub(crate) fn cell_is_blank(cell: &Option<SourceCell>) -> bool {
    match cell {
        None => true,
        Some(SourceCell::Number(_)) => false,
        Some(SourceCell::Text(text)) => text.trim().is_empty(),
    }
}

impl SourceTable {
    /// Export the layout: one row per section with its column headers and
    /// row count.
    ///
    /// Columns: `section` (id), `columns` (headers joined by `", "`) and
    /// `rows` (number of rows).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "section",
                    TableColumnData::String(self.sections.iter().map(|s| s.id.clone()).collect()),
                ),
                TableColumn::new(
                    "columns",
                    TableColumnData::String(
                        self.sections.iter().map(|s| s.headers.join(", ")).collect(),
                    ),
                ),
                TableColumn::new(
                    "rows",
                    TableColumnData::Int64(
                        self.sections.iter().map(|s| s.rows.len() as i64).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
        .map_err(Into::into)
    }

    /// Build a one-section table from rows a host has already split.
    ///
    /// Structural only: no label is interpreted and no header is read as a
    /// period.
    ///
    /// # Arguments
    ///
    /// * `section` - Identifier of the table (for example `"income"`), with
    ///   at least one letter or digit. It is part of each row's node id.
    /// * `headers` - Header of each value column, as reported.
    /// * `rows` - One `(label, cells)` pair per row, in reported order.
    ///   `cells` holds one entry per header, in the document's own units and
    ///   signs; `None` is a missing observation and a zero is a known zero.
    ///
    /// # Errors
    ///
    /// Returns the [`SourceTable::validate`] error.
    pub fn from_rows(
        section: &str,
        headers: &[&str],
        rows: &[(&str, Vec<Option<f64>>)],
    ) -> Result<Self> {
        let table = Self {
            sections: vec![SourceSection {
                id: section.to_string(),
                headers: headers.iter().map(|header| (*header).to_string()).collect(),
                rows: rows
                    .iter()
                    .map(|(label, cells)| SourceRow {
                        label: (*label).to_string(),
                        cells: cells
                            .iter()
                            .map(|cell| cell.map(SourceCell::Number))
                            .collect(),
                    })
                    .collect(),
            }],
        };
        table.validate()?;
        Ok(table)
    }

    /// Parse and validate a table document.
    ///
    /// # Arguments
    ///
    /// * `json` - One [`SourceTable`] as JSON text. Unknown fields are
    ///   rejected.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error for malformed JSON, or the
    /// [`SourceTable::validate`] error.
    pub fn from_json_str(json: &str) -> Result<Self> {
        let table: Self = serde_json::from_str(json)
            .map_err(|error| Error::invalid_input(format!("Invalid source table: {error}")))?;
        table.validate()?;
        Ok(table)
    }

    /// This table followed by the sections of another.
    ///
    /// Use it to combine the statements of one document, read as separate
    /// frames, into the one table an import takes.
    ///
    /// # Arguments
    ///
    /// * `other` - Table whose sections follow this table's, in order. Its
    ///   section ids must differ from this table's after [`fold_label`].
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error naming a section id both tables have.
    pub fn append(mut self, other: Self) -> Result<Self> {
        if let Some(repeated) = other.sections.iter().find(|section| {
            self.sections
                .iter()
                .any(|existing| fold_label(&existing.id) == fold_label(&section.id))
        }) {
            return Err(Error::invalid_input(format!(
                "Source table already has a section '{}'",
                repeated.id
            )));
        }
        self.sections.extend(other.sections);
        Ok(self)
    }

    /// Check the table's shape.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error for a section id with no letter or
    /// digit or one that repeats after [`fold_label`], a section with no
    /// value column, a row whose cell count differs from the header count,
    /// or a numeric cell that is not finite.
    pub fn validate(&self) -> Result<()> {
        let mut section_ids = IndexSet::new();
        for section in &self.sections {
            let id = section.id.as_str();
            let folded = fold_label(id);
            if folded.is_empty() {
                return Err(Error::invalid_input(format!(
                    "Source section id '{id}' has no letter or digit"
                )));
            }
            if !section_ids.insert(folded) {
                return Err(Error::invalid_input(format!(
                    "Source section '{id}' appears more than once"
                )));
            }
            if section.headers.is_empty() {
                return Err(Error::invalid_input(format!(
                    "Source section '{id}' has no value column"
                )));
            }
            for (index, row) in section.rows.iter().enumerate() {
                let position = index + 1;
                if row.cells.len() != section.headers.len() {
                    return Err(Error::invalid_input(format!(
                        "Source row '{}' (section '{id}', row {position}) has {} cells for {} \
                         columns",
                        row.label,
                        row.cells.len(),
                        section.headers.len()
                    )));
                }
                for (header, cell) in section.headers.iter().zip(&row.cells) {
                    if matches!(cell, Some(SourceCell::Number(value)) if !value.is_finite()) {
                        return Err(Error::invalid_input(format!(
                            "Source cell ('{}', '{header}') in section '{id}' is not finite; \
                             leave a missing cell empty",
                            row.label
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_checks_its_shape() {
        let table = SourceTable::from_rows("income", &["FY2024"], &[("Sales", vec![Some(1.0)])]);
        assert!(table.is_ok());
        // A parsed document may repeat a header, leave one blank, or leave a
        // label blank; the mapping addresses those by position.
        let parsed = SourceTable::from_rows("income", &["A", "A", ""], &[("", vec![None; 3])]);
        assert!(parsed.is_ok());
        for (section, headers, rows, message) in [
            ("income", vec![], vec![("Sales", vec![])], "no value column"),
            (
                "income",
                vec!["A"],
                vec![("Sales", vec![])],
                "0 cells for 1 columns",
            ),
            (
                "income",
                vec!["A"],
                vec![("Sales", vec![Some(f64::NAN)])],
                "not finite",
            ),
            ("(-)", vec!["A"], vec![], "has no letter or digit"),
        ] {
            let error = SourceTable::from_rows(section, &headers, &rows)
                .expect_err("invalid table")
                .to_string();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn cells_are_numbers_or_text_on_the_wire() {
        let table = SourceTable::from_json_str(
            r#"{ "sections": [ { "id": "income", "headers": ["A", "B", "C"],
                 "rows": [ { "label": "Sales", "cells": [1200, "(1,200)", null] } ] } ] }"#,
        )
        .expect("valid table");
        assert_eq!(
            table.sections[0].rows[0].cells,
            vec![
                Some(SourceCell::Number(1200.0)),
                Some(SourceCell::Text("(1,200)".to_string())),
                None
            ]
        );
        let json = serde_json::to_value(&table).expect("serializable");
        assert_eq!(
            json["sections"][0]["rows"][0]["cells"],
            serde_json::json!([1200.0, "(1,200)", null])
        );
    }

    #[test]
    fn append_combines_sections_and_rejects_a_repeat() {
        let income = SourceTable::from_rows("income", &["FY2024"], &[]).expect("income section");
        let balance = SourceTable::from_rows("balance", &["FY2024"], &[]).expect("balance section");
        let table = income.append(balance).expect("distinct sections");
        assert_eq!(table.sections.len(), 2);
        let again = SourceTable::from_rows("Balance:", &["FY2024"], &[]).expect("balance section");
        let error = table.append(again).expect_err("repeated section");
        assert!(
            error
                .to_string()
                .contains("already has a section 'Balance:'")
        );
    }
}
