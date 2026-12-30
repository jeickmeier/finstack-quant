//! Synchronous batch callbacks for nonlinear and simulated moments.

use super::input::{model_rows, py_to_serde};
use crate::bindings::extract::require_synchronous;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, type_error, value_error};
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

fn batch(result: Bound<'_, PyAny>, n: usize, q: usize) -> PyResult<Vec<Vec<f64>>> {
    require_synchronous(&result, "moment callback")?;
    if result.len()? != n {
        return Err(value_error(
            "moment callback returned the wrong number of rows",
        ));
    }
    let values = model_rows(&result, "moment callback", q)?;
    Ok(values.chunks_exact(q).map(<[f64]>::to_vec).collect())
}

#[doc = pydoc!("finstack_quant.econ._moments", "nonlinear_gmm")]
#[pyfunction]
pub(super) fn nonlinear_gmm<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
    model: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if !model.is_callable() {
        return Err(type_error("model must be callable"));
    }
    let spec: econ::MomentSpec = py_to_serde(py, spec, "MomentSpec")?;
    let mut exception = None;
    let fit = econ::nonlinear_gmm(&spec, |theta| {
        model
            .call1((theta,))
            .and_then(|result| batch(result, spec.observed.len(), spec.moments.len()))
            .map_err(|e| {
                exception = Some(e);
                finstack_quant_core::Error::Validation("Python moment callback failed".into())
            })
    })
    .map_err(|e| exception.unwrap_or_else(|| core_to_py(e)))?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._moments", "smm")]
#[pyfunction]
pub(super) fn smm<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
    simulator: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if !simulator.is_callable() {
        return Err(type_error("simulator must be callable"));
    }
    let spec: econ::SmmSpec = py_to_serde(py, spec, "SmmSpec")?;
    let mut exception = None;
    let fit = econ::smm(&spec, |theta, draws| {
        simulator
            .call1((theta, draws))
            .and_then(|result| batch(result, draws.len(), spec.model.moments.len()))
            .map_err(|e| {
                exception = Some(e);
                finstack_quant_core::Error::Validation("Python simulator callback failed".into())
            })
    })
    .map_err(|e| exception.unwrap_or_else(|| core_to_py(e)))?;
    serde_to_py(py, &fit)
}
