//! Shared byte adapters for regional input-output data.
//! Decode the selected document once. Inspection keeps signed cells and
//! margin discrepancies, while the strict reader checks the accounts.

mod archive;
mod reader;
mod workbook;

pub(super) use reader::Delimited;
pub(crate) use reader::digest;
pub use reader::{
    IoFormat, IoInspection, IoReadFit, IoReadSpec, IoReplacement, IoSheet, inspect_io, read_io,
};
