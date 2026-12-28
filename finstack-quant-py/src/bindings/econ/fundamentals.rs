//! Issuer forecasting, structural change and panel dynamics.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._fundamentals", "breaks")]
#[pyfunction]
pub(super) fn breaks<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BreaksSpec", econ::breaks)
}

#[doc = pydoc!("finstack_quant.econ._fundamentals", "dynamic_panel")]
#[pyfunction]
pub(super) fn dynamic_panel<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DynamicPanelSpec", econ::dynamic_panel)
}

#[doc = pydoc!("finstack_quant.econ._fundamentals", "mixed_effects")]
#[pyfunction]
pub(super) fn mixed_effects<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MixedEffectsSpec", econ::mixed_effects)
}

#[doc = pydoc!("finstack_quant.econ._fundamentals", "nardl")]
#[pyfunction]
pub(super) fn nardl<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "NardlSpec", econ::nardl)
}

#[doc = pydoc!("finstack_quant.econ._fundamentals", "predict_mixed")]
#[pyfunction]
pub(super) fn predict_mixed<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PredictMixedSpec", econ::predict_mixed)
}

#[doc = pydoc!("finstack_quant.econ._fundamentals", "mixed_effects_table")]
#[pyfunction]
pub(super) fn mixed_effects_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "MixedEffectsFit", econ::MixedEffectsFit::to_table)
}
