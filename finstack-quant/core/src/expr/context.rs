//! Column name resolution context for expression evaluation.
//!
//! Provides [`SimpleContext`], the single concrete context type used by
//! expression evaluators to resolve column references to array indices.

use crate::FxHashMap;

/// Column name → index context for expression evaluation.
///
/// This is the single concrete context type accepted by
/// [`CompiledExpr::eval`](crate::expr::CompiledExpr::eval).
/// Construct it from any ordered iterator of column names; the index of each
/// name in the iterator becomes its column index in the data arrays passed to
/// `eval`.
#[derive(Clone, Debug)]
pub struct SimpleContext {
    /// Column name to index mapping for O(1) resolution.
    column_indices: FxHashMap<String, usize>,
}

impl SimpleContext {
    /// Construct from an iterator of column names.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`](crate::Error::Validation) if any column
    /// name appears more than once.
    ///
    /// # Arguments
    ///
    /// * `columns` - Unique column names in the same order as the data arrays.
    pub fn new(columns: impl IntoIterator<Item = impl Into<String>>) -> crate::Result<Self> {
        let iter = columns.into_iter();
        let mut column_indices =
            FxHashMap::with_capacity_and_hasher(iter.size_hint().0, Default::default());
        for (idx, name) in iter.enumerate() {
            let name = name.into();
            match column_indices.entry(name) {
                std::collections::hash_map::Entry::Occupied(entry) => {
                    return Err(crate::Error::Validation(format!(
                        "duplicate column name: {}",
                        entry.key()
                    )));
                }
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(idx);
                }
            }
        }
        Ok(Self { column_indices })
    }
    /// Find the index of a column by name.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact, case-sensitive column name. Unknown names return `None`.
    pub fn get_index(&self, name: &str) -> Option<usize> {
        self.column_indices.get(name).copied()
    }
    pub(super) fn column_count(&self) -> usize {
        self.column_indices.len()
    }
}
