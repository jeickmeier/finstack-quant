//! Method-specific reference records and critical-value provenance.
//!
//! Resolve method families and fitted choices to a curated bibliography.
//! Data credits are independent caller-supplied text. Callers must inspect
//! unresolved keys before publishing a rendered bibliography.

mod catalog;
mod render;
mod resolve;
mod types;

pub use resolve::citations;
pub use types::*;
