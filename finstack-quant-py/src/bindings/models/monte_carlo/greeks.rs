//! Python bindings for Monte Carlo Greek estimators.
//!
//! Thin wrappers around the canonical GBM European finite-difference
//! convenience entry points in `finstack_quant_models::monte_carlo::greeks::gbm_european`.

use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate;
use finstack_quant_models::monte_carlo::greeks::gbm_european::{self, GbmEuropeanFdSpec};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.monte_carlo._greeks", "FiniteDiffEstimate")]
#[pyclass(
    name = "FiniteDiffEstimate",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyFiniteDiffEstimate {
    inner: FiniteDiffEstimate,
}

impl PyFiniteDiffEstimate {
    fn from_inner(inner: FiniteDiffEstimate) -> Self {
        Self { inner }
    }
}

serde_repr!(PyFiniteDiffEstimate, "FiniteDiffEstimate");
wire_methods!(
    PyFiniteDiffEstimate,
    FiniteDiffEstimate,
    "FiniteDiffEstimate",
    module = "finstack_quant.models.monte_carlo._greeks"
);
py_getters!(PyFiniteDiffEstimate("FiniteDiffEstimate", module = "finstack_quant.models.monte_carlo._greeks") |s| {
    mean -> f64 = s.inner.mean;
    std_dev -> f64 = s.inner.std_dev;
    stderr -> f64 = s.inner.stderr;
    ci_lower -> f64 = s.inner.ci_95.0;
    ci_upper -> f64 = s.inner.ci_95.1;
    independent_stderr -> f64 = s.inner.independent_stderr;
    num_paths -> usize = s.inner.num_paths;
    num_simulated_paths -> usize = s.inner.num_simulated_paths;
    num_valuations -> usize = s.inner.num_valuations;
    bump_fraction -> f64 = s.inner.bump_fraction;
    down_spot -> f64 = s.inner.down_spot;
    initial_spot -> f64 = s.inner.initial_spot;
    up_spot -> f64 = s.inner.up_spot;
    down_width -> f64 = s.inner.down_width;
    up_width -> f64 = s.inner.up_width;
    currency -> String = s.inner.currency.to_string();
    unit -> PyResult<String> = crate::bindings::extract::label(&s.inner.unit);
    grid -> Vec<f64> = s.inner.grid.clone();
    seed -> u64 = s.inner.seed;
    antithetic -> bool = s.inner.antithetic;
    use_parallel -> bool = s.inner.use_parallel;
    chunk_size -> usize = s.inner.chunk_size;
});

#[doc = pydoc!("finstack_quant.models.monte_carlo._greeks", "finite_diff_delta")]
#[pyfunction]
#[pyo3(signature = (spec))]
fn finite_diff_delta(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<PyFiniteDiffEstimate> {
    let spec: GbmEuropeanFdSpec = py_to_serde(py, spec, "GbmEuropeanFdSpec")?;
    py.detach(|| gbm_european::finite_diff_delta(spec))
        .map(PyFiniteDiffEstimate::from_inner)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.monte_carlo._greeks", "finite_diff_gamma")]
#[pyfunction]
#[pyo3(signature = (spec))]
fn finite_diff_gamma(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<PyFiniteDiffEstimate> {
    let spec: GbmEuropeanFdSpec = py_to_serde(py, spec, "GbmEuropeanFdSpec")?;
    py.detach(|| gbm_european::finite_diff_gamma(spec))
        .map(PyFiniteDiffEstimate::from_inner)
        .map_err(core_to_py)
}

pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyFiniteDiffEstimate>()?;
    m.add_function(wrap_pyfunction!(finite_diff_delta, m)?)?;
    m.add_function(wrap_pyfunction!(finite_diff_gamma, m)?)?;
    Ok(())
}
