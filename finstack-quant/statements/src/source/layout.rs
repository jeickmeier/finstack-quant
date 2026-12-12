//! How a mapping's entries meet the sections, columns and rows of a table.
//!
//! The import and [`SourceMapping::diff`] both walk a table with these, so
//! they agree on which row and which column an entry names.

use super::{MappedColumn, SourceMapping, SourceSection, SourceTable, cell_is_blank};
use crate::taxonomy::fold_label;
use indexmap::{IndexMap, IndexSet};

/// The name each section of a table goes by under a mapping.
pub(crate) struct SectionNames {
    /// One name per section, in table order: the mapping's name for it, or
    /// its own id.
    pub(crate) names: Vec<String>,
    /// One message per pair of sections that would share a name.
    pub(crate) clashes: Vec<String>,
    /// Section ids the mapping renames that the table does not have, as the
    /// mapping writes them.
    pub(crate) absent: Vec<String>,
}

impl SectionNames {
    /// Name the sections of `source` as `mapping` does.
    pub(crate) fn new(source: &SourceTable, mapping: &SourceMapping) -> Self {
        let renames: IndexMap<String, (&String, &String)> = mapping
            .sections
            .iter()
            .map(|(id, name)| (fold_label(id), (id, name)))
            .collect();
        let mut renamed = IndexSet::new();
        let mut taken: IndexMap<String, &str> = IndexMap::new();
        let mut names = Vec::with_capacity(source.sections.len());
        let mut clashes = Vec::new();
        for section in &source.sections {
            let folded = fold_label(&section.id);
            let name = match renames.get(&folded) {
                Some((_, name)) => {
                    renamed.insert(folded);
                    (*name).clone()
                }
                None => section.id.clone(),
            };
            if let Some(first) = taken.insert(fold_label(&name), &section.id) {
                clashes.push(format!(
                    "sections '{first}' and '{}' would both be '{name}'",
                    section.id
                ));
            }
            names.push(name);
        }
        let absent = renames
            .iter()
            .filter(|(folded, _)| !renamed.contains(*folded))
            .map(|(_, (id, _))| (*id).clone())
            .collect();
        Self {
            names,
            clashes,
            absent,
        }
    }
}

/// The identity of each row of `section`, in row order: folded section
/// name, folded label, occurrence.
///
/// Every row counts towards an occurrence, so a row that is blank in this
/// document does not renumber the rows after it.
pub(crate) fn row_keys(section: &SourceSection, name: &str) -> Vec<(String, String, u32)> {
    let section_key = fold_label(name);
    let mut occurrences: IndexMap<String, u32> = IndexMap::new();
    section
        .rows
        .iter()
        .map(|row| {
            let folded = fold_label(&row.label);
            let occurrence = occurrences.entry(folded.clone()).or_insert(0);
            *occurrence += 1;
            (section_key.clone(), folded, *occurrence)
        })
        .collect()
}

/// Whether no row of `section` holds a cell in the column at `index`.
pub(crate) fn column_is_blank(section: &SourceSection, index: usize) -> bool {
    section
        .rows
        .iter()
        .all(|row| cell_is_blank(&row.cells[index]))
}

/// The mapping's column entries by key, and which of them a table used.
pub(crate) struct ColumnEntries<'a> {
    by_key: IndexMap<super::ColumnKey, (usize, &'a MappedColumn)>,
    /// Index in `mapping.columns` of every entry a column resolved to.
    pub(crate) used: IndexSet<usize>,
}

impl<'a> ColumnEntries<'a> {
    /// Index the column entries of `mapping`.
    pub(crate) fn new(mapping: &'a SourceMapping) -> Self {
        Self {
            by_key: mapping
                .columns
                .iter()
                .enumerate()
                // `SourceMapping::validate` has checked every entry has a key.
                .filter_map(|(index, column)| Some((column.key()?, (index, column))))
                .collect(),
            used: IndexSet::new(),
        }
    }

    /// The entry for one column, marking it used. The most specific entry
    /// wins: a position, then a header within the section, then a header
    /// anywhere. A position entry that states a header matches only a
    /// column with that header.
    ///
    /// `section` is the folded section name, `position` counts from 1 and
    /// `header` is as reported.
    pub(crate) fn find(
        &mut self,
        section: &str,
        position: usize,
        header: &str,
    ) -> Option<(usize, &'a MappedColumn)> {
        let header_key = fold_label(header);
        let by_position = u32::try_from(position)
            .ok()
            .and_then(|position| {
                self.by_key
                    .get(&super::ColumnKey::Position(section.to_string(), position))
            })
            .filter(|(_, entry)| {
                entry
                    .header
                    .as_deref()
                    .is_none_or(|expected| fold_label(expected) == header_key)
            });
        let found = by_position
            .or_else(|| {
                self.by_key.get(&super::ColumnKey::Header(
                    Some(section.to_string()),
                    header_key.clone(),
                ))
            })
            .or_else(|| self.by_key.get(&super::ColumnKey::Header(None, header_key)))
            .copied()?;
        self.used.insert(found.0);
        Some(found)
    }
}
