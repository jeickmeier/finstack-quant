//! Paired performance tests and time-series diagnostics.

use super::input::{py_to_serde, vector};
use crate::bindings::dataframe_utils::{extract_real_f64, integer};
use crate::bindings::extract::require_synchronous;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, type_error};
use finstack_quant_econ as econ;
use numpy::PyUntypedArray;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyFloat, PyInt};

#[doc = pydoc!("finstack_quant.econ._diagnostics", "adf")]
#[pyfunction]
pub(super) fn adf<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::AdfSpec = py_to_serde(py, spec, "AdfSpec")?;
    let y = vector(y, "y")?;
    let test = py.detach(|| econ::adf(&y, &spec)).map_err(core_to_py)?;
    serde_to_py(py, &test)
}

#[doc = pydoc!("finstack_quant.econ._diagnostics", "hurst")]
#[pyfunction]
pub(super) fn hurst<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    #[pyo3(from_py_with = integer)] max_lag: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let fit = py.detach(|| econ::hurst(&y, max_lag)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._diagnostics", "mean_reversion")]
#[pyfunction]
pub(super) fn mean_reversion<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let fit = py.detach(|| econ::mean_reversion(&y)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

pub(super) fn metric_value(result: &Bound<'_, PyAny>) -> PyResult<f64> {
    if !result.is_exact_instance_of::<PyFloat>() && !result.is_exact_instance_of::<PyInt>() {
        if result.is_instance_of::<PyUntypedArray>() {
            return Err(type_error("metric must return a real scalar"));
        }
        if result.hasattr("__await__")? {
            require_synchronous(result, "metric")?;
        }
    }
    extract_real_f64(result, "metric result")
}

#[doc = pydoc!("finstack_quant.econ._diagnostics", "metric_test")]
#[pyfunction]
#[pyo3(signature = (a, b, metric, spec))]
pub(super) fn metric_test<'py>(
    py: Python<'py>,
    a: &Bound<'py, PyAny>,
    b: Option<&Bound<'py, PyAny>>,
    metric: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    if !metric.is_callable() {
        return Err(type_error("metric must be callable"));
    }
    let spec: econ::MetricSpec = py_to_serde(py, spec, "MetricSpec")?;
    let a = vector(a, "a")?;
    let b = b.map(|values| vector(values, "b")).transpose()?;
    // Rust stops on the first failure. Retain the Python exception and traceback.
    let mut callback_error = None;
    let evaluate = |values: &[f64]| {
        metric
            .call1((values,))
            .and_then(|result| metric_value(&result))
            .map_err(|error| {
                callback_error = Some(error);
                finstack_quant_core::Error::Validation("Python metric failed".into())
            })
    };
    let test = econ::metric_test(&a, b.as_deref(), evaluate, &spec)
        .map_err(|error| callback_error.unwrap_or_else(|| core_to_py(error)))?;
    serde_to_py(py, &test)
}

#[doc = pydoc!("finstack_quant.econ._diagnostics", "sharpe_test")]
#[pyfunction]
pub(super) fn sharpe_test<'py>(
    py: Python<'py>,
    a: &Bound<'py, PyAny>,
    b: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::SharpeSpec = py_to_serde(py, spec, "SharpeSpec")?;
    let a = vector(a, "a")?;
    let b = vector(b, "b")?;
    let test = py
        .detach(|| econ::sharpe_test(&a, &b, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &test)
}
