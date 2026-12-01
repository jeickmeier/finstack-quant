//! `CalibrationResultEnvelope`: calibrated market plus plan-level and per-step reports.

use super::report::PyCalibrationReport;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::table_builders::TableBuilder;
use crate::errors::{contract_to_py, core_to_py, serde_json_to_py};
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

    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner))
            .map_err(|error| {
                serde_json_to_py(error, "failed to serialize CalibrationResultEnvelope")
            })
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.market")]
    #[getter]
    fn market(&self) -> PyResult<PyMarketContext> {
        self.inner
            .result
            .market()
            .map(PyMarketContext::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.step_report")]
    #[pyo3(text_signature = "($self, step_id)")]
    fn step_report(&self, step_id: &str) -> PyResult<PyCalibrationReport> {
        let report = self.inner.result.step_report(step_id).map_err(core_to_py)?;
        Ok(PyCalibrationReport::from_inner(report.clone()))
    }

    fn __repr__(&self) -> String {
        let n = self.inner.result.step_reports.len();
        format!(
            "CalibrationResultEnvelope(success={}, steps={n}, iterations={}, max_residual_ratio={:.2e})",
            if self.inner.result.report.success {
                "True"
            } else {
                "False"
            },
            self.inner.result.report.iterations,
            self.inner
                .result
                .report
                .max_residual_ratio
                .unwrap_or(f64::NAN),
        )
    }
}

crate::bindings::macros::py_getters!(PyCalibrationResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.success")]
    success -> bool = s.inner.result.report.success;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.report")]
    report -> PyCalibrationReport = PyCalibrationReport::from_inner(s.inner.result.report.clone());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.step_ids")]
    step_ids -> Vec<String> = s.inner.result.step_ids();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._result", "CalibrationResultEnvelope.iterations")]
    iterations -> usize = s.inner.result.report.iterations;
});

impl PyCalibrationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let n = self.inner.result.step_reports.len();
        let mut ids: Vec<String> = Vec::with_capacity(n);
        let mut successes: Vec<bool> = Vec::with_capacity(n);
        let mut iters: Vec<i64> = Vec::with_capacity(n);
        let mut max_res: Vec<f64> = Vec::with_capacity(n);
        let mut rmses: Vec<f64> = Vec::with_capacity(n);
        let mut worst: Vec<Option<String>> = Vec::with_capacity(n);
        let mut reasons: Vec<String> = Vec::with_capacity(n);

        for (id, report) in &self.inner.result.step_reports {
            ids.push(id.clone());
            successes.push(report.success);
            iters.push(i64::try_from(report.iterations).unwrap_or(i64::MAX));
            max_res.push(report.max_residual);
            rmses.push(report.rmse);
            worst.push(report.worst_quote_id.clone());
            reasons.push(report.convergence_reason.clone());
        }

        TableBuilder::new()
            .utf8("step_id", ids)?
            .bool("success", successes)?
            .i64("iterations", iters)?
            .f64("max_residual", max_res)?
            .f64("rmse", rmses)?
            .nullable_utf8("worst_quote_id", worst)?
            .utf8("convergence_reason", reasons)?
            .build()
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
    encode = encode_json,
    decode = decode_json
);
