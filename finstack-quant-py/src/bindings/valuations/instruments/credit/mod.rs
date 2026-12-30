//! Typed credit instruments: `CreditDefaultSwap`, `CdsIndex`, `CdsTranche`
//! and `CdsOption`, plus their small typed helper classes (`CdsIndexParams`,
//! `CdsIndexConstituent`, `CdsTrancheParams`) and the finite pool loss.
//! Mirrors the `PyBond` pattern in `bond.rs`.

mod cds;
mod cds_index;
mod cds_option;
mod cds_tranche;

use pyo3::prelude::*;

pub(crate) use cds::PyCreditDefaultSwap;
pub(super) use cds::PyCreditDefaultSwapBuilder;
pub(crate) use cds_index::PyCdsIndex;
pub(super) use cds_index::PyCdsIndexBuilder;
pub(crate) use cds_option::PyCdsOption;
pub(super) use cds_option::PyCdsOptionBuilder;
pub(crate) use cds_tranche::PyCdsTranche;
pub(super) use cds_tranche::PyCdsTrancheBuilder;

/// Register related classes and functions on the instruments submodule.
pub fn register(py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    cds_index::register(py, m)?;
    cds_tranche::register(py, m)?;
    Ok(())
}

/// Names this module contributes to `finstack_quant.valuations.instruments.__all__`.
///
/// Extend this list (sorted) when adding a class or function here; `mod.rs`
/// merges every submodule list so registration stays in one place per file.
pub(crate) const EXPORTS: &[&str] = &[
    "CdsIndexConstituent",
    "CdsIndexParams",
    "CdsTrancheParams",
    "PoolLossDistribution",
    "expected_pool_loss",
    "pool_loss_distribution",
];
