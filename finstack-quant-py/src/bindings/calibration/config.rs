//! Typed calibration settings: `CalibrationConfig`, `SolverConfig`, `ValidationConfig`, `RateBounds`.

use crate::bindings::macros::wire_methods;
use crate::bindings::module_utils::{fields_from_py, py_to_json_value};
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
    if obj.is_none() {
        return Ok(CalibrationConfig::default());
    }
    if let Ok(config) = obj.cast::<PyCalibrationConfig>() {
        return Ok(config.borrow().inner.clone());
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

    fn __repr__(&self) -> String {
        format!(
            "SolverConfig(tolerance={:e}, max_iterations={})",
            self.inner.tolerance(),
            self.inner.max_iterations()
        )
    }
}

crate::bindings::macros::py_getters!(PySolverConfig |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "SolverConfig.tolerance")]
    tolerance -> f64 = s.inner.tolerance();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "SolverConfig.max_iterations")]
    max_iterations -> usize = s.inner.max_iterations();
});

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
    fn for_currency(currency: &str) -> PyResult<Self> {
        let currency = crate::bindings::module_utils::parse_currency(currency)?;
        Ok(Self::from_inner(RateBounds::for_currency(currency)))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "RateBounds.emerging_markets")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn emerging_markets() -> Self {
        Self::from_inner(RateBounds::emerging_markets())
    }

    fn __repr__(&self) -> String {
        format!(
            "RateBounds(min_rate={}, max_rate={})",
            self.inner.min_rate, self.inner.max_rate
        )
    }
}

crate::bindings::macros::py_getters!(PyRateBounds |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "RateBounds.min_rate")]
    min_rate -> f64 = s.inner.min_rate;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._config", "RateBounds.max_rate")]
    max_rate -> f64 = s.inner.max_rate;
});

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
    validate,
    to_dict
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

crate::bindings::macros::py_getters!(PyCalibrationConfig |s| {
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.solver")]
    solver -> PySolverConfig = PySolverConfig::from_inner(s.inner.solver.clone());
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.use_parallel")]
    use_parallel -> bool = s.inner.use_parallel;
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.fail_on_bad_fit")]
    fail_on_bad_fit -> bool = s.inner.fail_on_bad_fit;
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.compute_diagnostics")]
    compute_diagnostics -> bool = s.inner.compute_diagnostics;
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.validation_mode")]
    validation_mode -> String = s.inner.validation_mode.as_str().to_string();
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.rate_bounds")]
    rate_bounds -> PyRateBounds = PyRateBounds::from_inner(s.inner.rate_bounds.clone());
    #[doc = pydoc!("finstack_quant.calibration._config", "CalibrationConfig.validation")]
    validation -> PyValidationConfig = PyValidationConfig::from_inner(s.inner.validation.clone());
});

crate::bindings::macros::serde_repr!(PyCalibrationConfig, "CalibrationConfig");

wire_methods!(
    PyCalibrationConfig,
    CalibrationConfig,
    "CalibrationConfig",
    module = "finstack_quant.calibration._config",
    validate,
    to_dict
);
