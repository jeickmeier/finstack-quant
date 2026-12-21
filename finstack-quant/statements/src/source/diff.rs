//! What changed between a saved mapping and a newly reported table.

use super::layout::{ColumnEntries, SectionNames, column_is_blank, row_keys};
use super::{MappedColumn, MappedRow, SourceMapping, SourceTable};
use crate::error::{Error, Result};
use crate::taxonomy::fold_label;
use indexmap::IndexSet;
use serde::{Deserialize, Serialize};

/// How a newly reported table differs from the layout a mapping records.
///
/// Returned by [`SourceMapping::diff`]. Every list is empty when the mapping
/// covers the table exactly. A renamed row is one gone row and one new row;
/// the two are not paired.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MappingDiff {
    /// Rows of the table that hold a cell and have no entry in the mapping,
    /// in table order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_rows: Vec<NewRow>,

    /// Mapping entries whose row the table does not have, in mapping order.
    /// Each carries what the row was: its item, its kind or its ignore
    /// reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone_rows: Vec<MappedRow>,

    /// Columns of the table that hold a cell and have no entry in the
    /// mapping, in table order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_columns: Vec<NewColumn>,

    /// Mapping entries whose column the table does not have, in mapping
    /// order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone_columns: Vec<MappedColumn>,

    /// Section ids the mapping gives a short name that the table does not
    /// have, as the mapping writes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone_sections: Vec<String>,
}

/// A table row the mapping has no entry for.
///
/// `source`, `section` and `occurrence` are the fields a
/// [`MappedRow`] names the row by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRow {
    /// The row's label as reported.
    pub source: String,

    /// Section the row is in, under the name the mapping gives it.
    pub section: String,

    /// Which row of that label within the section, counted from 1.
    pub occurrence: u32,

    /// Position of the row in its section, counted from 1.
    pub row: usize,
}

/// A table column the mapping has no entry for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewColumn {
    /// The column's header as reported. May be blank.
    pub header: String,

    /// Section the column is in, under the name the mapping gives it.
    pub section: String,

    /// Position of the column among the section's value columns, counted
    /// from 1.
    pub column: usize,
}

impl MappingDiff {
    /// Whether the mapping covers the table exactly: nothing new, nothing
    /// gone.
    pub fn is_empty(&self) -> bool {
        self.new_rows.is_empty()
            && self.gone_rows.is_empty()
            && self.new_columns.is_empty()
            && self.gone_columns.is_empty()
            && self.gone_sections.is_empty()
    }

    /// Export one row per change, in the order new columns, gone columns,
    /// new rows, gone rows, gone sections.
    ///
    /// Columns: `change` (`"new column"`, `"column gone"`, `"new row"`,
    /// `"row gone"` or `"section gone"`), `label` (the header, row label or
    /// section id), `section` (null for a column entry that covers every
    /// section) and `was` (what a gone row was: its item, its kind or
    /// `"ignored: <reason>"`; null otherwise).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let mut change = Vec::new();
        let mut label = Vec::new();
        let mut section = Vec::new();
        let mut was: Vec<Option<String>> = Vec::new();
        let mut push = |kind: &str, text: String, place: Option<String>, before: Option<String>| {
            change.push(kind.to_string());
            label.push(text);
            section.push(place);
            was.push(before);
        };
        for column in &self.new_columns {
            push(
                "new column",
                column.header.clone(),
                Some(column.section.clone()),
                None,
            );
        }
        for column in &self.gone_columns {
            let text = column
                .header
                .clone()
                .or_else(|| column.column.map(|position| format!("column {position}")))
                .unwrap_or_default();
            push("column gone", text, column.section.clone(), None);
        }
        for row in &self.new_rows {
            push(
                "new row",
                row.source.clone(),
                Some(row.section.clone()),
                None,
            );
        }
        for row in &self.gone_rows {
            let before = row
                .to
                .clone()
                .or_else(|| {
                    row.kind.map(|kind| {
                        serde_json::to_value(kind)
                            .ok()
                            .and_then(|value| value.as_str().map(str::to_string))
                            .unwrap_or_default()
                    })
                })
                .or_else(|| {
                    row.ignore
                        .as_ref()
                        .map(|reason| format!("ignored: {reason}"))
                });
            push(
                "row gone",
                row.source.clone(),
                Some(row.section.clone()),
                before,
            );
        }
        for gone in &self.gone_sections {
            push("section gone", gone.clone(), Some(gone.clone()), None);
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("change", TableColumnData::String(change)),
                TableColumn::new("label", TableColumnData::String(label)),
                TableColumn::new("section", TableColumnData::NullableString(section)),
                TableColumn::new("was", TableColumnData::NullableString(was)),
            ],
            Default::default(),
        )
        .map_err(Into::into)
    }
}

impl SourceMapping {
    /// Compare this mapping with a table, such as the next period's
    /// document, without importing it.
    ///
    /// Rows and columns are matched exactly as
    /// [`ModelBuilder::import_mapped`](crate::builder::ModelBuilder::import_mapped)
    /// matches them: a row by section, folded label and occurrence, a column
    /// by position or folded header. Each entry of the result is a coverage
    /// problem that import would reject, and an empty result means that
    /// import would raise none. No cell is read and no taxonomy is
    /// consulted, so a number that does not parse or a target that is not an
    /// item is not reported here, and neither is what follows from a gone
    /// row, such as a total row that still names it in `total_of`.
    ///
    /// # Arguments
    ///
    /// * `source` - The reported document to compare with. A row or column
    ///   with no cell at all (a heading row, a spacer column) is never new.
    ///
    /// # Errors
    ///
    /// Returns the [`SourceTable::validate`] or [`SourceMapping::validate`]
    /// error for an invalid input, and an invalid-input error when two
    /// sections of the table would go by one name under this mapping.
    pub fn diff(&self, source: &SourceTable) -> Result<MappingDiff> {
        source.validate()?;
        self.validate()?;
        let SectionNames {
            names,
            clashes,
            absent,
        } = SectionNames::new(source, self);
        if !clashes.is_empty() {
            return Err(Error::invalid_input(format!(
                "Cannot compare: {}",
                clashes.join("; ")
            )));
        }

        let listed: IndexSet<_> = self.rows.iter().map(MappedRow::key).collect();
        let mut columns = ColumnEntries::new(self);
        let mut seen = IndexSet::new();
        let mut diff = MappingDiff {
            gone_sections: absent,
            ..MappingDiff::default()
        };
        for (section, name) in source.sections.iter().zip(&names) {
            let folded = fold_label(name);
            // One header entry dates one column, as the import requires.
            let mut dated = IndexSet::new();
            for (index, header) in section.headers.iter().enumerate() {
                let known = match columns.find(&folded, index + 1, header) {
                    Some((entry_index, entry)) => {
                        entry.column.is_some()
                            || entry.period.is_none()
                            || dated.insert(entry_index)
                    }
                    None => column_is_blank(section, index),
                };
                if !known {
                    diff.new_columns.push(NewColumn {
                        header: header.clone(),
                        section: name.clone(),
                        column: index + 1,
                    });
                }
            }
            for (index, (row, key)) in section.rows.iter().zip(row_keys(section, name)).enumerate()
            {
                if listed.contains(&key) {
                    seen.insert(key);
                } else if !row.is_blank() {
                    diff.new_rows.push(NewRow {
                        source: row.label.clone(),
                        section: name.clone(),
                        occurrence: key.2,
                        row: index + 1,
                    });
                }
            }
        }
        diff.gone_rows = self
            .rows
            .iter()
            .filter(|row| !seen.contains(&row.key()))
            .cloned()
            .collect();
        diff.gone_columns = self
            .columns
            .iter()
            .enumerate()
            .filter(|(index, _)| !columns.used.contains(index))
            .map(|(_, column)| column.clone())
            .collect();
        Ok(diff)
    }
}
