//! Typed calibration report, diagnostics, quote-quality and validation-report wrappers.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::label;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_calibration::api::validate::CalibrationValidationReport;
use finstack_quant_calibration::{CalibrationDiagnostics, CalibrationReport, QuoteQuality};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.calibration._report", "QuoteQuality")]
#[pyclass(name = "QuoteQuality", module = "finstack_quant.calibration", frozen)]
#[derive(Clone)]
pub struct PyQuoteQuality {
    pub(crate) inner: QuoteQuality,
}

impl PyQuoteQuality {
    pub(crate) fn from_inner(inner: QuoteQuality) -> Self {
        Self { inner }
    }
}

py_getters!(PyQuoteQuality("QuoteQuality", module = "finstack_quant.calibration._report") |s| {
    quote_label -> String = s.inner.quote_label.clone();
    quote_value -> Option<f64> = s.inner.quote_value;
    residual -> f64 = s.inner.residual;
    sensitivity -> Option<f64> = s.inner.sensitivity;
    sensitivity_unavailable_reason -> PyResult<Option<String>> =
        s.inner.sensitivity_unavailable_reason.as_ref().map(label).transpose();
});

serde_repr!(PyQuoteQuality, "QuoteQuality");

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
    frozen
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

py_getters!(PyCalibrationDiagnostics("CalibrationDiagnostics", module = "finstack_quant.calibration._report") |s| {
    per_quote -> Vec<PyQuoteQuality> = s
        .inner
        .per_quote
        .iter()
        .cloned()
        .map(PyQuoteQuality::from_inner)
        .collect();
    condition_number -> Option<f64> = s.inner.condition_number;
    numerical_rank -> Option<usize> = s.inner.numerical_rank;
    conditioning_unavailable_reason -> PyResult<Option<String>> =
        s.inner.conditioning_unavailable_reason.as_ref().map(label).transpose();
    jacobian -> Option<Vec<Vec<Option<f64>>>> = s.inner.jacobian.clone();
    max_residual -> f64 = s.inner.max_residual;
    rms_residual -> f64 = s.inner.rms_residual;
});

serde_repr!(PyCalibrationDiagnostics, "CalibrationDiagnostics");

impl PyCalibrationDiagnostics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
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

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationReport")]
#[pyclass(
    name = "CalibrationReport",
    module = "finstack_quant.calibration",
    frozen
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

py_getters!(PyCalibrationReport("CalibrationReport", module = "finstack_quant.calibration._report") |s| {
    diagnostics -> Option<PyCalibrationDiagnostics> = s
        .inner
        .diagnostics
        .clone()
        .map(PyCalibrationDiagnostics::from_inner);
    success -> bool = s.inner.success;
    iterations -> usize = s.inner.iterations;
    objective_value -> f64 = s.inner.objective_value;
    max_residual -> f64 = s.inner.max_residual;
    rmse -> f64 = s.inner.rmse;
    max_residual_ratio -> Option<f64> = s.inner.max_residual_ratio;
    rmse_ratio -> Option<f64> = s.inner.rmse_ratio;
    validation_passed -> bool = s.inner.validation_passed;
    validation_error -> Option<String> = s.inner.validation_error.clone();
    convergence_reason -> String = s.inner.convergence_reason.clone();
    solver_tolerance -> f64 = s.inner.solver_config.tolerance();
    solver_max_iterations -> usize = s.inner.solver_config.max_iterations();
    model_version -> Option<String> = s.inner.model_version.clone();
    worst_quote_id -> Option<String> = s.inner.worst_quote_id.clone();
    worst_quote_residual -> Option<f64> = s.inner.worst_quote_residual;
    success_tolerance -> Option<f64> = s.inner.success_tolerance;
    solver_method -> PyResult<Option<String>> = s.inner.solver_method.as_ref().map(label).transpose();
    residual_units -> PyResult<Option<String>> = s.inner.residual_units.as_ref().map(label).transpose();
});

py_py_getters!(PyCalibrationReport("CalibrationReport", module = "finstack_quant.calibration._report") |s, py, 'py| {
    residuals -> PyResult<Bound<'py, PyDict>> = {
        let dict = PyDict::new(py);
        for (key, value) in &s.inner.residuals {
            dict.set_item(key, *value)?;
        }
        Ok(dict)
    };
    metadata -> PyResult<Bound<'py, PyDict>> = {
        let dict = PyDict::new(py);
        for (key, value) in &s.inner.metadata {
            dict.set_item(key, value)?;
        }
        Ok(dict)
    };
});

serde_getters!(
    PyCalibrationReport(
        "CalibrationReport",
        module = "finstack_quant.calibration._report"
    ) | s
        | {
            fitted_slices = &s.inner.fitted_slices;
        }
);

serde_repr!(PyCalibrationReport, "CalibrationReport");

impl PyCalibrationReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCalibrationReport,
    "CalibrationReport",
    module = "finstack_quant.calibration._report"
);
plot_accessor!(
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
    frozen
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

py_getters!(PyCalibrationValidationReport("CalibrationValidationReport", module = "finstack_quant.calibration._report") |s| {
    is_valid -> bool = s.inner.is_valid();
});

serde_getters!(
    PyCalibrationValidationReport(
        "CalibrationValidationReport",
        module = "finstack_quant.calibration._report"
    ) | s
        | {
            errors = &s.inner.errors;
            dependency_graph = &s.inner.dependency_graph;
        }
);

serde_repr!(PyCalibrationValidationReport, "CalibrationValidationReport");

impl PyCalibrationValidationReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

#[pymethods]
impl PyCalibrationValidationReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._report", "CalibrationValidationReport.to_dependency_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_dependency_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_dependency_table().map_err(core_to_py)?)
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
