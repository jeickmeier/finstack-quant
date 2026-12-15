//! Survival analysis, competing exits and ordered grade transitions.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._credit", "competing_risks")]
#[pyfunction]
pub(super) fn competing_risks<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CompetingRisksSpec", econ::competing_risks)
}

#[doc = pydoc!("finstack_quant.econ._credit", "evaluate_migration")]
#[pyfunction]
pub(super) fn evaluate_migration<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EvaluateMigrationSpec", econ::evaluate_migration)
}

#[doc = pydoc!("finstack_quant.econ._credit", "evaluate_survival")]
#[pyfunction]
pub(super) fn evaluate_survival<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EvaluateSurvivalSpec", econ::evaluate_survival)
}

#[doc = pydoc!("finstack_quant.econ._credit", "facility_path")]
#[pyfunction]
pub(super) fn facility_path<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FacilityPathSpec", econ::facility_path)
}

#[doc = pydoc!("finstack_quant.econ._credit", "migration")]
#[pyfunction]
pub(super) fn migration<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MigrationSpec", econ::migration)
}

#[doc = pydoc!("finstack_quant.econ._credit", "predict_migration")]
#[pyfunction]
pub(super) fn predict_migration<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PredictMigrationSpec", econ::predict_migration)
}

#[doc = pydoc!("finstack_quant.econ._credit", "predict_survival")]
#[pyfunction]
pub(super) fn predict_survival<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PredictSurvivalSpec", econ::predict_survival)
}

#[doc = pydoc!("finstack_quant.econ._credit", "survival")]
#[pyfunction]
pub(super) fn survival<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SurvivalSpec", econ::survival)
}
