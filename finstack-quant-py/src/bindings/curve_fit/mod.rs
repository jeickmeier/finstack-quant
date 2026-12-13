//! Python bindings for penalized additive curve fits.
//!
//! A model is data: [`spec::PyModelSpec`] wraps the Rust `ModelSpec`, whose
//! constructor and strict loader run every check in Rust. [`fit::fit`]
//! builds the table the Rust fit reads from the columns of a data frame that
//! the spec names, and returns the fitted model.

pub(crate) mod fit;
pub(crate) mod spec;

use fit::{PyDiagnostics, PyFittedModel};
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
    m.add_class::<PyDiagnostics>()?;
    m.add_class::<PyFittedModel>()?;
    m.add_class::<PyModelSpec>()?;
    m.add_function(wrap_pyfunction!(fit::fit, &m)?)?;
    let all = PyList::new(py, ["Diagnostics", "FittedModel", "ModelSpec", "fit"])?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)
}
