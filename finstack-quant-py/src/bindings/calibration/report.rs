//! Typed calibration report, diagnostics, quote-quality and validation-report wrappers.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::table_builders::TableBuilder;
use finstack_quant_calibration::api::validate::CalibrationValidationReport;
use finstack_quant_calibration::{CalibrationDiagnostics, CalibrationReport, QuoteQuality};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.calibration._report", "QuoteQuality")]
#[pyclass(
    name = "QuoteQuality",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyQuoteQuality {
    pub(crate) inner: QuoteQuality,
}

impl PyQuoteQuality {
    pub(crate) fn from_inner(inner: QuoteQuality) -> Self {
        Self { inner }
    }
}

crate::bindings::macros::py_getters!(PyQuoteQuality |s| {
    #[doc = pydoc!("finstack_quant.calibration._report", "QuoteQuality.quote_label")]
    quote_label -> String = s.inner.quote_label.clone();
    #[doc = pydoc!("finstack_quant.calibration._report", "QuoteQuality.quote_value")]
    quote_value -> Option<f64> = s.inner.quote_value;
    #[doc = pydoc!("finstack_quant.calibration._report", "QuoteQuality.residual")]
    residual -> f64 = s.inner.residual;
    #[doc = pydoc!("finstack_quant.calibration._report", "QuoteQuality.sensitivity")]
    sensitivity -> f64 = s.inner.sensitivity;
});

crate::bindings::macros::serde_repr!(PyQuoteQuality, "QuoteQuality");

wire_methods!(
    PyQuoteQuality,
    QuoteQuality,
    "QuoteQuality",
    module = "finstack_quant.calibration._report"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationDiagnostics")]
#[pyclass(
    name = "CalibrationDiagnostics",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationDiagnostics {
    pub(crate) inner: CalibrationDiagnostics,
}

impl PyCalibrationDiagnostics {
    pub(crate) fn from_inner(inner: CalibrationDiagnostics) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCalibrationDiagnostics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationDiagnostics.per_quote")]
    #[getter]
    fn per_quote(&self) -> Vec<PyQuoteQuality> {
        self.inner
            .per_quote
            .iter()
            .cloned()
            .map(PyQuoteQuality::from_inner)
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "CalibrationDiagnostics(quotes={}, max_residual={:.3e}, rms_residual={:.3e})",
            self.inner.per_quote.len(),
            self.inner.max_residual,
            self.inner.rms_residual
        )
    }
}

crate::bindings::macros::py_getters!(PyCalibrationDiagnostics |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationDiagnostics.condition_number")]
    condition_number -> Option<f64> = s.inner.condition_number;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationDiagnostics.jacobian")]
    jacobian -> Option<Vec<Vec<f64>>> = s.inner.jacobian.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationDiagnostics.max_residual")]
    max_residual -> f64 = s.inner.max_residual;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationDiagnostics.rms_residual")]
    rms_residual -> f64 = s.inner.rms_residual;
});

impl PyCalibrationDiagnostics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        quote_quality_table(&self.inner.per_quote)
    }
}

tabular_methods!(
    PyCalibrationDiagnostics,
    "CalibrationDiagnostics",
    module = "finstack_quant.calibration._report"
);
wire_methods!(
    PyCalibrationDiagnostics,
    CalibrationDiagnostics,
    "CalibrationDiagnostics",
    module = "finstack_quant.calibration._report"
);

/// Build the per-quote quality table shared by diagnostics and residual exports.
fn quote_quality_table(rows: &[QuoteQuality]) -> PyResult<PyArrowTable> {
    let n = rows.len();
    let mut ids = Vec::with_capacity(n);
    let mut quote_values = Vec::with_capacity(n);
    let mut residuals = Vec::with_capacity(n);
    let mut sensitivities = Vec::with_capacity(n);
    for row in rows {
        ids.push(row.quote_label.clone());
        quote_values.push(row.quote_value.unwrap_or(f64::NAN));
        residuals.push(row.residual);
        sensitivities.push(row.sensitivity);
    }
    TableBuilder::new()
        .utf8("quote_id", ids)?
        .f64("quote_value", quote_values)?
        .f64("residual", residuals)?
        .f64("sensitivity", sensitivities)?
        .build()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport")]
#[pyclass(
    name = "CalibrationReport",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationReport {
    pub(crate) inner: CalibrationReport,
}

impl PyCalibrationReport {
    pub(crate) fn from_inner(inner: CalibrationReport) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCalibrationReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.residuals")]
    #[getter]
    fn residuals<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (key, value) in &self.inner.residuals {
            dict.set_item(key, *value)?;
        }
        Ok(dict)
    }

    #[doc = pydoc!("finstack_quant.calibration._report", "CalibrationReport.metadata")]
    #[getter]
    fn metadata<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (key, value) in &self.inner.metadata {
            dict.set_item(key, value)?;
        }
        Ok(dict)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.fitted_slices")]
    #[getter]
    fn fitted_slices<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.fitted_slices)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.diagnostics")]
    #[getter]
    fn diagnostics(&self) -> Option<PyCalibrationDiagnostics> {
        self.inner
            .diagnostics
            .clone()
            .map(PyCalibrationDiagnostics::from_inner)
    }

    fn __repr__(&self) -> String {
        format!(
            "CalibrationReport(success={}, quotes={}, iterations={}, max_residual={:.3e}, rmse={:.3e})",
            crate::bindings::repr_support::py_bool(self.inner.success),
            self.inner.residuals.len(),
            self.inner.iterations,
            self.inner.max_residual,
            self.inner.rmse
        )
    }
}

crate::bindings::macros::py_getters!(PyCalibrationReport |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.success")]
    success -> bool = s.inner.success;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.iterations")]
    iterations -> usize = s.inner.iterations;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.objective_value")]
    objective_value -> f64 = s.inner.objective_value;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.max_residual")]
    max_residual -> f64 = s.inner.max_residual;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.rmse")]
    rmse -> f64 = s.inner.rmse;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.max_residual_ratio")]
    max_residual_ratio -> Option<f64> = s.inner.max_residual_ratio;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.rmse_ratio")]
    rmse_ratio -> Option<f64> = s.inner.rmse_ratio;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.validation_passed")]
    validation_passed -> bool = s.inner.validation_passed;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.validation_error")]
    validation_error -> Option<String> = s.inner.validation_error.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.convergence_reason")]
    convergence_reason -> String = s.inner.convergence_reason.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.solver_tolerance")]
    solver_tolerance -> f64 = s.inner.solver_config.tolerance();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.solver_max_iterations")]
    solver_max_iterations -> usize = s.inner.solver_config.max_iterations();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.model_version")]
    model_version -> Option<String> = s.inner.model_version.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.worst_quote_id")]
    worst_quote_id -> Option<String> = s.inner.worst_quote_id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.worst_quote_residual")]
    worst_quote_residual -> Option<f64> = s.inner.worst_quote_residual;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport.success_tolerance")]
    success_tolerance -> Option<f64> = s.inner.success_tolerance;
    #[doc = pydoc!("finstack_quant.calibration._report", "CalibrationReport.solver_method")]
    solver_method -> Option<&'static str> = s.inner.solver_method.map(|method| method.as_str());
    #[doc = pydoc!("finstack_quant.calibration._report", "CalibrationReport.residual_units")]
    residual_units -> Option<&'static str> = s.inner.residual_units.map(|units| units.as_str());
});

impl PyCalibrationReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        quote_quality_table(&self.inner.quote_rows())
    }
}

tabular_methods!(
    PyCalibrationReport,
    "CalibrationReport",
    module = "finstack_quant.calibration._report"
);
wire_methods!(
    PyCalibrationReport,
    CalibrationReport,
    "CalibrationReport",
    module = "finstack_quant.calibration._report"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationValidationReport")]
#[pyclass(
    name = "CalibrationValidationReport",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationValidationReport {
    pub(crate) inner: CalibrationValidationReport,
}

impl PyCalibrationValidationReport {
    pub(crate) fn from_inner(inner: CalibrationValidationReport) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCalibrationValidationReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationValidationReport.errors")]
    #[getter]
    fn errors<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.errors)
    }

    #[doc = pydoc!(
        "finstack_quant.calibration._report",
        "CalibrationValidationReport.dependency_graph"
    )]
    #[getter]
    fn dependency_graph<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.dependency_graph)
    }

    fn __repr__(&self) -> String {
        format!(
            "CalibrationValidationReport(errors={}, steps={})",
            self.inner.errors.len(),
            self.inner.dependency_graph.nodes.len()
        )
    }
}

crate::bindings::macros::py_getters!(PyCalibrationValidationReport |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationValidationReport.is_valid")]
    is_valid -> bool = s.inner.is_valid();
});

impl PyCalibrationValidationReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let mut kinds = Vec::with_capacity(self.inner.errors.len());
        let mut steps: Vec<Option<String>> = Vec::with_capacity(self.inner.errors.len());
        let mut messages = Vec::with_capacity(self.inner.errors.len());
        for error in &self.inner.errors {
            kinds.push(error.kind_str().to_string());
            steps.push(error.step_id().map(str::to_string));
            messages.push(error.to_string());
        }
        TableBuilder::new()
            .utf8("kind", kinds)?
            .nullable_utf8("step_id", steps)?
            .utf8("message", messages)?
            .build()
    }
}

tabular_methods!(
    PyCalibrationValidationReport,
    "CalibrationValidationReport",
    module = "finstack_quant.calibration._report"
);
wire_methods!(
    PyCalibrationValidationReport,
    CalibrationValidationReport,
    "CalibrationValidationReport",
    module = "finstack_quant.calibration._report"
);
