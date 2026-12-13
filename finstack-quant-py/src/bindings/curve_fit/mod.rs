//! Python bindings for penalized additive curve fits.
//!
//! A model is data: [`spec::PyModelSpec`] wraps the Rust `ModelSpec`, whose
//! constructor and strict loader run every check in Rust.

pub(crate) mod spec;

use pyo3::prelude::*;
use pyo3::types::PyList;
use spec::PyModelSpec;

/// Register the curve_fit submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "curve_fit")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit", "__module__"),
    )?;
    m.add_class::<PyModelSpec>()?;
    let all = PyList::new(py, ["ModelSpec"])?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)
}
