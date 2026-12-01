//! Python bindings for `finstack_quant_core::math`.

pub(crate) mod compounding;
mod linalg;
mod special_functions;
mod stats;
mod summation;

use pyo3::prelude::*;
use pyo3::types::PyList;

/// Register the `math` submodule on the parent `core` module.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "math")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.math", "__module__"),
    )?;

    m.add_class::<compounding::PyCompounding>()?;
    linalg::register(py, &m)?;
    stats::register(py, &m)?;
    special_functions::register(py, &m)?;
    summation::register(py, &m)?;

    let all = PyList::new(
        py,
        [
            "Compounding",
            "linalg",
            "special_functions",
            "stats",
            "summation",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
