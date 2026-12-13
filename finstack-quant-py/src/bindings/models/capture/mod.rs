//! Access to selected path and lattice diagnostics from pricing.

mod datasets;

use crate::bindings::pydoc::pydoc;
pub(crate) use datasets::PyPricingCapture;
use datasets::{PyPathDataset, PyTreeDataset, with_path_chunks};
use pyo3::prelude::*;
use pyo3::types::PyList;

pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "capture")?;
    m.setattr(
        "__doc__",
        pydoc!("finstack_quant.models.capture", "__module__"),
    )?;
    m.add_class::<PyPricingCapture>()?;
    m.add_class::<PyPathDataset>()?;
    m.add_class::<PyTreeDataset>()?;
    m.add_function(wrap_pyfunction!(with_path_chunks, &m)?)?;
    m.setattr(
        "__all__",
        PyList::new(
            py,
            [
                "PricingCapture",
                "PathDataset",
                "TreeDataset",
                "with_path_chunks",
            ],
        )?,
    )?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
