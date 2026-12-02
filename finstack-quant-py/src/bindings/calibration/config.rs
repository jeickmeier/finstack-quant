//! Typed calibration settings: `CalibrationConfig`, `SolverConfig`, `ValidationConfig`, `RateBounds`.

use crate::bindings::json_bridge::{fields_from_py, py_to_json_value};
use crate::bindings::macros::{py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_calibration::validation::{RateBounds, ValidationConfig};
use finstack_quant_calibration::{CalibrationConfig, SolverConfig};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use serde_json::Value;

/// Extract settings from `CalibrationConfig | dict | None` (None → Rust defaults).
pub(crate) fn extract_config(
    py: Python<'_>,
    obj: Option<&Bound<'_, PyAny>>,
) -> PyResult<CalibrationConfig> {
    let Some(obj) = obj else {
        return Ok(CalibrationConfig::default());
    };
    if let Ok(config) = obj.cast::<PyCalibrationConfig>() {
        return Ok(config.borrow().inner.clone());
    }
    if obj.is_instance_of::<pyo3::types::PyString>() {
        return Err(crate::errors::type_error(
            "calibration settings must be a CalibrationConfig or dict, not a string; load JSON text with CalibrationConfig.from_json or json.loads",
        ));
    }
    let overrides = py_to_json_value(py, obj, "calibration settings")?;
    CalibrationConfig::default()
        .with_json_overrides(overrides)
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "SolverConfig")]
#[pyclass(
    name = "SolverConfig",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PySolverConfig {
    pub(crate) inner: SolverConfig,
}

impl PySolverConfig {
    pub(crate) fn from_inner(inner: SolverConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PySolverConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "SolverConfig.__init__")]
    #[new]
    #[pyo3(signature = (tolerance = None, max_iterations = None))]
    #[pyo3(text_signature = "(tolerance=None, max_iterations=None)")]
    fn new(tolerance: Option<f64>, max_iterations: Option<usize>) -> PyResult<Self> {
        let mut inner = SolverConfig::default();
        if let Some(tolerance) = tolerance {
            inner = inner.with_tolerance(tolerance);
        }
        if let Some(max_iterations) = max_iterations {
            inner = inner.with_max_iterations(max_iterations);
        }
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

py_getters!(PySolverConfig("SolverConfig", module = "finstack_quant.calibration._config") |s| {
    tolerance -> f64 = s.inner.tolerance();
    max_iterations -> usize = s.inner.max_iterations();
});

serde_repr!(PySolverConfig, "SolverConfig");

wire_methods!(
    PySolverConfig,
    SolverConfig,
    "SolverConfig",
    module = "finstack_quant.calibration._config",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "RateBounds")]
#[pyclass(
    name = "RateBounds",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyRateBounds {
    pub(crate) inner: RateBounds,
}

impl PyRateBounds {
    pub(crate) fn from_inner(inner: RateBounds) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyRateBounds {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "RateBounds.__init__")]
    #[new]
    #[pyo3(text_signature = "(min_rate, max_rate)")]
    fn new(min_rate: f64, max_rate: f64) -> PyResult<Self> {
        RateBounds::new(min_rate, max_rate)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "RateBounds.for_currency")]
    #[staticmethod]
    #[pyo3(text_signature = "(currency)")]
    fn for_currency(currency: &Bound<'_, PyAny>) -> PyResult<Self> {
        let currency = crate::bindings::core::currency::extract_currency(currency)?;
        Ok(Self::from_inner(RateBounds::for_currency(currency)))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "RateBounds.emerging_markets")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn emerging_markets() -> Self {
        Self::from_inner(RateBounds::emerging_markets())
    }
}

py_getters!(PyRateBounds("RateBounds", module = "finstack_quant.calibration._config") |s| {
    min_rate -> f64 = s.inner.min_rate;
    max_rate -> f64 = s.inner.max_rate;
});

serde_repr!(PyRateBounds, "RateBounds");

wire_methods!(
    PyRateBounds,
    RateBounds,
    "RateBounds",
    module = "finstack_quant.calibration._config",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "ValidationConfig")]
#[pyclass(
    name = "ValidationConfig",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyValidationConfig {
    pub(crate) inner: ValidationConfig,
}

impl PyValidationConfig {
    pub(crate) fn from_inner(inner: ValidationConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyValidationConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "ValidationConfig.__init__")]
    #[new]
    #[pyo3(signature = (**overrides))]
    #[pyo3(text_signature = "(**overrides)")]
    fn new(py: Python<'_>, overrides: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: ValidationConfig = fields_from_py(py, overrides, "ValidationConfig")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

crate::bindings::macros::serde_repr!(PyValidationConfig, "ValidationConfig");

wire_methods!(
    PyValidationConfig,
    ValidationConfig,
    "ValidationConfig",
    module = "finstack_quant.calibration._config",
    validate
);

#[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig")]
#[pyclass(
    name = "CalibrationConfig",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationConfig {
    pub(crate) inner: CalibrationConfig,
}

impl PyCalibrationConfig {
    pub(crate) fn from_inner(inner: CalibrationConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCalibrationConfig {
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.__init__")]
    #[new]
    #[pyo3(signature = (**overrides))]
    #[pyo3(text_signature = "(**overrides)")]
    fn new(py: Python<'_>, overrides: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let overrides = match overrides {
            Some(dict) => py_to_json_value(py, dict.as_any(), "calibration config overrides")?,
            None => Value::Object(serde_json::Map::new()),
        };
        CalibrationConfig::default()
            .with_json_overrides(overrides)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }
}

py_getters!(PyCalibrationConfig("CalibrationConfig", module = "finstack_quant.calibration._config") |s| {
    solver -> PySolverConfig = PySolverConfig::from_inner(s.inner.solver.clone());
    use_parallel -> bool = s.inner.use_parallel;
    fail_on_bad_fit -> bool = s.inner.fail_on_bad_fit;
    compute_diagnostics -> bool = s.inner.compute_diagnostics;
    validation_mode -> String = s.inner.validation_mode.as_str().to_string();
    rate_bounds -> PyRateBounds = PyRateBounds::from_inner(s.inner.rate_bounds.clone());
    validation -> PyValidationConfig = PyValidationConfig::from_inner(s.inner.validation.clone());
});

serde_repr!(PyCalibrationConfig, "CalibrationConfig");

wire_methods!(
    PyCalibrationConfig,
    CalibrationConfig,
    "CalibrationConfig",
    module = "finstack_quant.calibration._config",
    validate
);
