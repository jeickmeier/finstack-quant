//! Python bindings for penalized additive curve fits.
//!
//! A model is data: [`spec::PyModelSpec`] wraps the Rust `ModelSpec`, whose
//! constructor and strict loader run every check in Rust. [`fit::fit`]
//! builds the table the Rust fit reads from the columns of a data frame that
//! the spec names, and returns the fitted model. [`publish::PyPublishedCurve`]
//! wraps the curves a fit publishes: it loads through the Rust strict loader
//! and reads a value for a [`publish::PyCurveQuery`] or its wire dict.

pub(crate) mod fit;
pub(crate) mod publish;
pub(crate) mod spec;

use fit::{PyDiagnostics, PyFittedModel};
use publish::{PyCurveQuery, PyPublishedCurve};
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
    m.add_class::<PyCurveQuery>()?;
    m.add_class::<PyDiagnostics>()?;
    m.add_class::<PyFittedModel>()?;
    m.add_class::<PyModelSpec>()?;
    m.add_class::<PyPublishedCurve>()?;
    m.add_function(wrap_pyfunction!(fit::fit, &m)?)?;
    let all = PyList::new(
        py,
        [
            "CurveQuery",
            "Diagnostics",
            "FittedModel",
            "ModelSpec",
            "PublishedCurve",
            "fit",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)
}
