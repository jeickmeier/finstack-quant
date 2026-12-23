//! Access to selected path and lattice diagnostics from pricing.

mod datasets;

use crate::bindings::pydoc::pydoc;
pub(crate) use datasets::PyPricingCapture;
use datasets::{PyPathDataset, PyTreeDataset, with_path_chunks};
use pyo3::prelude::*;

pub(crate) fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "capture",
        pydoc!("finstack_quant.models.capture", "__module__"),
        &[
            "PricingCapture",
            "PathDataset",
            "TreeDataset",
            "with_path_chunks",
        ],
        |m| {
            m.add_class::<PyPricingCapture>()?;
            m.add_class::<PyPathDataset>()?;
            m.add_class::<PyTreeDataset>()?;
            m.add_function(wrap_pyfunction!(with_path_chunks, m)?)?;
            Ok(())
        },
    )
}
