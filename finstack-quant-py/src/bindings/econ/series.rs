//! Two-sided filtering and spectral estimates.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._series", "hp")]
#[pyfunction]
pub(super) fn hp<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "HpSpec", econ::hp)
}

#[doc = pydoc!("finstack_quant.econ._series", "spectrum")]
#[pyfunction]
pub(super) fn spectrum<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SpectrumSpec", econ::spectrum)
}
