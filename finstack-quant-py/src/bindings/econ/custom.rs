//! Synchronous least-squares covariance estimation.
use super::input::py_to_serde;
use crate::bindings::extract::require_synchronous;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, type_error};
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._custom","custom_covariance")]
#[pyfunction]
pub(super) fn custom_covariance<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
    estimator: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if !estimator.is_callable() {
        return Err(type_error("estimator must be callable"));
    }
    let spec: econ::CustomCovarianceSpec = py_to_serde(py, spec, "CustomCovarianceSpec")?;
    let mut exception = None;
    let fit = econ::custom_covariance(&spec, |context| {
        serde_to_py(py, context)
            .and_then(|argument| estimator.call1((argument,)))
            .and_then(|result| {
                require_synchronous(&result, "covariance estimator")?;
                let output = result
                    .cast::<PyDict>()
                    .map_err(|_| type_error("covariance estimator must return a dict"))?;
                py_to_serde(py, output, "CovarianceOutput")
            })
            .map_err(|e| {
                exception = Some(e);
                finstack_quant_core::Error::Validation("Python covariance estimator failed".into())
            })
    })
    .map_err(|e| exception.unwrap_or_else(|| core_to_py(e)))?;
    serde_to_py(py, &fit)
}
