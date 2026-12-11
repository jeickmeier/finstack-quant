//! A borrower's statements as reported, and the mapping onto standard items.
//!
//! [`SourceTable`](crate::source::SourceTable) is the reported document: one section per table, each with
//! its column headers and labelled rows of numbers. It carries the borrower's
//! own labels and layout and gives nothing a meaning.
//!
//! [`SourceMapping`](crate::source::SourceMapping) is the saved, reviewable record of how one borrower's
//! layout maps onto a [`Taxonomy`](crate::taxonomy::Taxonomy): which column
//! is which period, which row is which standard item, and the scale and sign
//! of each. The library never infers a scale, a sign or a period.
//!
//! [`ModelBuilder::import_mapped`](crate::builder::ModelBuilder::import_mapped)
//! applies a mapping to a table.
//!
//! # Example
//!
//! ```
//! use finstack_quant_statements::source::{SourceMapping, SourceTable};
//!
//! # fn main() -> finstack_quant_statements::Result<()> {
//! let source = SourceTable::from_rows(
//!     "income",
//!     &["FY2024"],
//!     &[("Total net sales", vec![Some(1200.0)]), ("Product costs", vec![Some(-700.0)])],
//! )?;
//! let mapping = SourceMapping::from_json_str(
//!     r#"{ "taxonomy": "corporate", "scale": 1000, "periods": { "FY2024": "2024" },
//!          "rows": [
//!            { "source": "Total net sales", "section": "income", "to": "revenue" },
//!            { "source": "Product costs", "section": "income", "to": "cogs", "sign": -1 } ] }"#,
//! )?;
//! assert_eq!(source.sections[0].rows.len(), mapping.rows.len());
//! # Ok(())
//! # }
//! ```

use crate::error::{Error, Result};
use crate::taxonomy::{ItemKind, fold_label};
use finstack_quant_core::currency::Currency;
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};

/// A borrower's reported statements: one section per table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceTable {
    /// The tables of the document, in document order. Section ids are unique.
    pub sections: Vec<SourceSection>,
}

/// One reported table: column headers and labelled rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceSection {
    /// Identifier of the table within the document (for example `"income"`).
    /// Part of a row's identity.
    pub id: String,

    /// Header of each value column, as reported (for example `"FY2024"`).
    pub headers: Vec<String>,

    /// Rows in reported order.
    pub rows: Vec<SourceRow>,
}

/// One reported row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceRow {
    /// The borrower's label, as reported.
    pub label: String,

    /// One cell per header, in header order, in the document's own units and
    /// signs. `null` is a missing observation; a zero is a known zero.
    pub cells: Vec<Option<f64>>,
}

impl SourceTable {
    /// Build a one-section table from rows a host has already split.
    ///
    /// Structural only: no label is interpreted and no header is read as a
    /// period.
    ///
    /// # Arguments
    ///
    /// * `section` - Identifier of the table (for example `"income"`), with
    ///   at least one letter or digit. It is part of each row's node id.
    /// * `headers` - Header of each value column, as reported. Not blank and
    ///   unique within the section.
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
                        cells: cells.clone(),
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
    ///   section ids must differ from this table's.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error naming a section id both tables have.
    pub fn append(mut self, other: Self) -> Result<Self> {
        if let Some(repeated) = other.sections.iter().find(|section| {
            self.sections
                .iter()
                .any(|existing| existing.id == section.id)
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
    /// digit or one that repeats, a
    /// section with no header, a blank or repeated header, a blank row label,
    /// a row whose cell count differs from the header count, or a cell that
    /// is not finite.
    pub fn validate(&self) -> Result<()> {
        let mut section_ids = IndexSet::new();
        for section in &self.sections {
            let id = section.id.as_str();
            if fold_label(id).is_empty() {
                return Err(Error::invalid_input(format!(
                    "Source section id '{id}' has no letter or digit"
                )));
            }
            if !section_ids.insert(id) {
                return Err(Error::invalid_input(format!(
                    "Source section '{id}' appears more than once"
                )));
            }
            if section.headers.is_empty() {
                return Err(Error::invalid_input(format!(
                    "Source section '{id}' has no value column"
                )));
            }
            let mut headers = IndexSet::new();
            for header in &section.headers {
                if header.trim().is_empty() {
                    return Err(Error::invalid_input(format!(
                        "Source section '{id}' has a blank column header"
                    )));
                }
                if !headers.insert(header.as_str()) {
                    return Err(Error::invalid_input(format!(
                        "Source section '{id}' has column '{header}' more than once"
                    )));
                }
            }
            for (index, row) in section.rows.iter().enumerate() {
                let position = index + 1;
                if fold_label(&row.label).is_empty() {
                    return Err(Error::invalid_input(format!(
                        "Source section '{id}' row {position} has no label"
                    )));
                }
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
                    if cell.is_some_and(|value| !value.is_finite()) {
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

/// How one borrower's reported layout maps onto a taxonomy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceMapping {
    /// Identifier of the taxonomy the `to` targets belong to (for example
    /// `"corporate"`).
    pub taxonomy: String,

    /// Factor that turns a reported figure into units: `1000` for a document
    /// in thousands. Applies to every row without its own `scale`.
    #[serde(default = "unit_scale")]
    pub scale: f64,

    /// Currency of the reported figures. When given, every imported
    /// observation is money in this currency; when absent, a plain number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<Currency>,

    /// Period of each column header: header as reported to period identifier
    /// (`"FY2024"` to `"2024"`). Every header of the table must be listed.
    pub periods: IndexMap<String, String>,

    /// One entry per source row. Every row of the table must be listed.
    pub rows: Vec<MappedRow>,
}

/// What becomes of one source row: mapped to a standard item, kept as an
/// unmapped line, or ignored with a reason.
///
/// Exactly one of `to`, `kind` and `ignore` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MappedRow {
    /// The borrower's label. Compared after
    /// [`fold_label`], so case, punctuation and
    /// spacing do not matter.
    pub source: String,

    /// Identifier of the section the row is in.
    pub section: String,

    /// Which row of that label within the section, counted from 1, for a
    /// label the section repeats (`"Other"`).
    #[serde(default = "first_occurrence", skip_serializing_if = "is_first")]
    pub occurrence: u32,

    /// Taxonomy item the row is part of. Several rows with one target sum
    /// into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,

    /// `1` adds the reported figure to the item and `-1` subtracts it, for a
    /// document that reports the row with the opposite sign to the item's.
    /// Only with `to`.
    #[serde(default = "positive_sign", skip_serializing_if = "is_positive")]
    pub sign: i8,

    /// Scale of this row, replacing the mapping's (`1` for a per-share row
    /// in a document in thousands).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,

    /// Whether a row kept without a target is a flow or a balance. Required
    /// for such a row, because it sets how the line rolls up; a mapped row
    /// takes the kind of its item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ItemKind>,

    /// `scalar` imports this row as plain numbers although the mapping has a
    /// currency, for a row that is not money (headcount, a share count, a
    /// percentage). Absent, the row follows the mapping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<RowUnit>,

    /// Why the row is not imported. An ignored row leaves no node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore: Option<String>,
}

/// Unit of one row, where it differs from the mapping's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RowUnit {
    /// A plain number, not money.
    Scalar,
}

fn unit_scale() -> f64 {
    1.0
}

fn first_occurrence() -> u32 {
    1
}

// serde's `skip_serializing_if` passes the field by reference.
fn is_first(occurrence: &u32) -> bool {
    *occurrence == 1
}

fn positive_sign() -> i8 {
    1
}

// serde's `skip_serializing_if` passes the field by reference.
fn is_positive(sign: &i8) -> bool {
    *sign == 1
}

impl MappedRow {
    /// The row's identity within a table: section, folded label, occurrence.
    pub(crate) fn key(&self) -> (String, String, u32) {
        (
            self.section.clone(),
            fold_label(&self.source),
            self.occurrence,
        )
    }

    /// The row as an error message names it.
    pub(crate) fn describe(&self) -> String {
        describe_row(&self.source, &self.section, self.occurrence)
    }
}

/// A row as an error message names it.
pub(crate) fn describe_row(label: &str, section: &str, occurrence: u32) -> String {
    if occurrence == 1 {
        format!("'{label}' (section '{section}')")
    } else {
        format!("'{label}' (section '{section}', occurrence {occurrence})")
    }
}

impl SourceMapping {
    /// Parse and validate a mapping document.
    ///
    /// # Arguments
    ///
    /// * `json` - One [`SourceMapping`] as JSON text. Unknown fields are
    ///   rejected.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error for malformed JSON, or the
    /// [`SourceMapping::validate`] error.
    pub fn from_json_str(json: &str) -> Result<Self> {
        let mapping: Self = serde_json::from_str(json)
            .map_err(|error| Error::invalid_input(format!("Invalid source mapping: {error}")))?;
        mapping.validate()?;
        Ok(mapping)
    }

    /// Check the mapping on its own, without a table or a taxonomy.
    ///
    /// # Errors
    ///
    /// Returns one invalid-input error listing every problem: a scale that
    /// is not finite or is zero, no period column, a period that is not a
    /// period identifier, a blank label or section, an occurrence of zero, a
    /// row that does not set exactly one of `to`, `kind` and `ignore`, a
    /// sign other than `1` or `-1` or a sign without `to`, a unit or scale
    /// on an ignored row, a blank ignore reason, or two entries for one row.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Vec::new();
        if !self.scale.is_finite() || self.scale == 0.0 {
            problems.push(format!("scale {} is not a nonzero number", self.scale));
        }
        if self.periods.is_empty() {
            problems.push("no period column is mapped".to_string());
        }
        for (header, period) in &self.periods {
            if let Err(error) = period.parse::<finstack_quant_core::dates::PeriodId>() {
                problems.push(format!("column '{header}' maps to '{period}': {error}"));
            }
        }
        let mut keys = IndexSet::new();
        for row in &self.rows {
            let name = row.describe();
            if fold_label(&row.source).is_empty() {
                problems.push(format!("row {name} has no label"));
            }
            if row.section.trim().is_empty() {
                problems.push(format!("row {name} has no section"));
            }
            if row.occurrence == 0 {
                problems.push(format!("row {name}: occurrence counts from 1"));
            }
            let outcomes = usize::from(row.to.is_some())
                + usize::from(row.kind.is_some())
                + usize::from(row.ignore.is_some());
            if outcomes != 1 {
                problems.push(format!(
                    "row {name} must set exactly one of 'to' (a standard item), 'kind' (kept \
                     unmapped) and 'ignore' (a reason)"
                ));
            }
            if row.sign != 1 && row.sign != -1 {
                problems.push(format!("row {name}: sign {} is not 1 or -1", row.sign));
            } else if row.sign == -1 && row.to.is_none() {
                problems.push(format!("row {name}: sign applies only to a mapped row"));
            }
            if row
                .scale
                .is_some_and(|scale| !scale.is_finite() || scale == 0.0)
            {
                problems.push(format!("row {name}: scale is not a nonzero number"));
            }
            if row.ignore.is_some() && (row.unit.is_some() || row.scale.is_some()) {
                problems.push(format!("row {name}: an ignored row takes no unit or scale"));
            }
            if row
                .ignore
                .as_deref()
                .is_some_and(|reason| reason.trim().is_empty())
            {
                problems.push(format!("row {name}: the ignore reason is blank"));
            }
            if !keys.insert(row.key()) {
                problems.push(format!("row {name} is listed more than once"));
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(Error::invalid_input(format!(
                "Invalid source mapping: {}",
                problems.join("; ")
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping(rows: &str) -> Result<SourceMapping> {
        SourceMapping::from_json_str(&format!(
            r#"{{ "taxonomy": "corporate", "periods": {{ "FY2024": "2024" }}, "rows": {rows} }}"#
        ))
    }

    #[test]
    fn a_table_checks_its_shape() {
        let table = SourceTable::from_rows("income", &["FY2024"], &[("Sales", vec![Some(1.0)])]);
        assert!(table.is_ok());
        for (headers, rows, message) in [
            (vec![], vec![("Sales", vec![])], "no value column"),
            (
                vec!["A", "A"],
                vec![("Sales", vec![None, None])],
                "more than once",
            ),
            (vec!["A"], vec![("Sales", vec![])], "0 cells for 1 columns"),
            (vec!["A"], vec![(" - ", vec![None])], "has no label"),
            (
                vec!["A"],
                vec![("Sales", vec![Some(f64::NAN)])],
                "not finite",
            ),
        ] {
            let error = SourceTable::from_rows("income", &headers, &rows)
                .expect_err("invalid table")
                .to_string();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn append_combines_sections_and_rejects_a_repeat() {
        let income = SourceTable::from_rows("income", &["FY2024"], &[]).expect("income section");
        let balance = SourceTable::from_rows("balance", &["FY2024"], &[]).expect("balance section");
        let table = income.append(balance.clone()).expect("distinct sections");
        assert_eq!(table.sections.len(), 2);
        let error = table.append(balance).expect_err("repeated section");
        assert!(
            error
                .to_string()
                .contains("already has a section 'balance'")
        );
    }

    #[test]
    fn a_mapping_round_trips_without_its_defaults() {
        let mapping = mapping(
            r#"[{ "source": "Sales", "section": "income", "to": "revenue" },
                { "source": "Costs", "section": "income", "to": "cogs", "sign": -1 }]"#,
        )
        .expect("valid mapping");
        assert_eq!(mapping.scale, 1.0);
        assert_eq!(mapping.rows[0].occurrence, 1);
        let json = serde_json::to_value(&mapping).expect("serializable");
        assert_eq!(
            json["rows"][0],
            serde_json::json!({ "source": "Sales", "section": "income", "to": "revenue" })
        );
        assert_eq!(json["rows"][1]["sign"], -1);
    }

    #[test]
    fn a_mapping_lists_every_problem() {
        let error = mapping(
            r#"[{ "source": "Sales", "section": "income" },
                { "source": "Costs", "section": "income", "to": "cogs", "sign": 2 },
                { "source": "Other", "section": "income", "kind": "flow", "sign": -1 },
                { "source": "Notes", "section": "income", "ignore": " ", "unit": "scalar" },
                { "source": "SALES.", "section": "income", "to": "revenue" }]"#,
        )
        .expect_err("invalid mapping")
        .to_string();
        for message in [
            "'Sales' (section 'income') must set exactly one of",
            "sign 2 is not 1 or -1",
            "sign applies only to a mapped row",
            "the ignore reason is blank",
            "an ignored row takes no unit or scale",
            "'SALES.' (section 'income') is listed more than once",
        ] {
            assert!(error.contains(message), "{message}: {error}");
        }
    }
}
