//! Ordered validation, predictive calibration and regularized regression.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._validation", "encompassing")]
#[pyfunction]
pub(super) fn encompassing<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EncompassingSpec", econ::encompassing)
}

#[doc = pydoc!("finstack_quant.econ._validation", "folds")]
#[pyfunction]
pub(super) fn folds<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FoldsSpec", econ::folds)
}

#[doc = pydoc!("finstack_quant.econ._validation", "model_confidence_set")]
#[pyfunction]
pub(super) fn model_confidence_set<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "ModelConfidenceSetSpec",
        econ::model_confidence_set,
    )
}

#[doc = pydoc!("finstack_quant.econ._validation", "penalized")]
#[pyfunction]
pub(super) fn penalized<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PenalizedSpec", econ::penalized)
}

#[doc = pydoc!("finstack_quant.econ._validation", "predict_penalized")]
#[pyfunction]
pub(super) fn predict_penalized<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PredictPenalizedSpec", econ::predict_penalized)
}

#[doc = pydoc!("finstack_quant.econ._validation", "recalibrate")]
#[pyfunction]
pub(super) fn recalibrate<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "RecalibrateSpec", econ::recalibrate)
}
