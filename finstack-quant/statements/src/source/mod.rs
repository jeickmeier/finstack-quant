//! A borrower's statements as reported, and the mapping onto standard items.
//!
//! [`crate::source::SourceTable`] is the reported document: one
//! section per table, each with its column headers and labelled rows of
//! cells. It carries the borrower's own labels and layout and gives nothing
//! a meaning. A numeric frame gives numeric cells;
//! [`SourceTable::from_markdown`](crate::source::SourceTable::from_markdown)
//! reads the pipe tables a document parser emits and keeps every cell as
//! text.
//!
//! [`crate::source::SourceMapping`] is the saved, reviewable
//! record of how one borrower's layout maps onto a
//! [`Taxonomy`](crate::taxonomy::Taxonomy): which column is which period,
//! which row is which standard item, the scale and sign of each, and how a
//! text cell is read. The library never infers a scale, a sign, a period or
//! the meaning of a dash.
//!
//! [`ModelBuilder::import_mapped`](crate::builder::ModelBuilder::import_mapped)
//! applies a mapping to a table. It is the only place a cell becomes a
//! number.
//!
//! # Example
//!
//! ```
//! use finstack_quant_statements::source::{SourceMapping, SourceTable};
//!
//! # fn main() -> finstack_quant_statements::Result<()> {
//! let source = SourceTable::from_markdown(
//!     "## Income statement\n\
//!      | $ in thousands | FY2024 | FY2023 |\n\
//!      | --- | ---: | ---: |\n\
//!      | Total net sales | 1,200 | 1,100 |\n\
//!      | Product costs | (700) | (650) |\n",
//! )?;
//! let mapping = SourceMapping::from_json_str(
//!     r#"{ "taxonomy": "corporate", "scale": 1000,
//!          "sections": { "Income statement": "income" },
//!          "columns": [ { "header": "FY2024", "period": "2024" },
//!                       { "header": "FY2023", "period": "2023" } ],
//!          "rows": [
//!            { "source": "Total net sales", "section": "income", "to": "revenue" },
//!            { "source": "Product costs", "section": "income", "to": "cogs", "sign": -1 } ] }"#,
//! )?;
//! assert_eq!(source.sections[0].id, "Income statement");
//! assert_eq!(source.sections[0].rows.len(), mapping.rows.len());
//! # Ok(())
//! # }
//! ```

pub(crate) mod cell;
mod diff;
pub(crate) mod layout;
mod mapping;
mod markdown;
mod suggest;
mod table;

pub use diff::{MappingDiff, NewColumn, NewRow};
pub use mapping::{
    ColumnBasis, DashMeaning, MappedColumn, MappedRow, NumberFormat, RowUnit, SourceMapping,
    TotalChild,
};
pub(crate) use mapping::{ColumnKey, describe_row};
pub use suggest::{
    CANDIDATE_THRESHOLD, MAX_CANDIDATES, RowDecision, RowSuggestion, SuggestedItem,
    SuggestionStatus, suggestions_table,
};
pub(crate) use table::cell_is_blank;
pub use table::{SourceCell, SourceRow, SourceSection, SourceTable};
