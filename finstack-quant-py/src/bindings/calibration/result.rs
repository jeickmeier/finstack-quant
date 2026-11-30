//! `CalibrationResultEnvelope`: calibrated market plus plan-level and per-step reports.

use super::report::PyCalibrationReport;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::{contract_to_py, core_to_py};
use finstack_quant_calibration::api::schema::CalibrationResultEnvelope;
use finstack_quant_core::contract::LoadLimits;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope")]
#[pyclass(
    name = "CalibrationResultEnvelope",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationResult {
    pub(crate) inner: CalibrationResultEnvelope,
}

impl PyCalibrationResult {
    pub(crate) fn from_inner(inner: CalibrationResultEnvelope) -> Self {
        Self { inner }
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let (inner, _) = py
            .detach(|| {
                CalibrationResultEnvelope::from_slice_strict(
                    json.as_bytes(),
                    &LoadLimits::default(),
                )
            })
            .map_err(|error| contract_to_py(py, error))?;
        Ok(Self::from_inner(inner))
    }
}

#[pymethods]
impl PyCalibrationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.content_hash")]
    fn content_hash(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| self.inner.content_hash()).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.step_report")]
    #[pyo3(text_signature = "($self, step_id)")]
    fn step_report(&self, step_id: &str) -> PyResult<PyCalibrationReport> {
        let report = self.inner.result.step_report(step_id).map_err(core_to_py)?;
        Ok(PyCalibrationReport::from_inner(report.clone()))
    }
}

py_getters!(PyCalibrationResult("CalibrationResultEnvelope", module = "finstack_quant.calibration._result") |s| {
    market -> PyResult<PyMarketContext> = s
        .inner
        .result
        .market()
        .map(PyMarketContext::from_inner)
        .map_err(core_to_py);
    success -> bool = s.inner.result.report.success;
    report -> PyCalibrationReport = PyCalibrationReport::from_inner(s.inner.result.report.clone());
    step_ids -> Vec<String> = s.inner.result.step_ids();
    iterations -> usize = s.inner.result.report.iterations;
});

serde_repr!(PyCalibrationResult, "CalibrationResultEnvelope");

impl PyCalibrationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCalibrationResult,
    "CalibrationResultEnvelope",
    module = "finstack_quant.calibration._result"
);

wire_methods!(
    PyCalibrationResult,
    "CalibrationResultEnvelope",
    module = "finstack_quant.calibration._result",
    decode = decode_json
);
