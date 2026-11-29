//! Python bindings for `finstack_quant_core::config`.

use std::collections::BTreeMap;

use crate::bindings::core::currency::extract_currency;
use crate::bindings::dataframe_utils::is_bool_scalar;
use crate::bindings::macros::{label_enum, typed_or_label, wire_methods};
use crate::bindings::module_utils::py_to_serde;
use crate::errors::{core_to_py, type_error, value_error};
use finstack_quant_core::config::{FinstackConfig, RoundingMode, ToleranceConfig};
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "RoundingMode")]
#[pyclass(
    module = "finstack_quant.core.config",
    name = "RoundingMode",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyRoundingMode {
    /// Underlying Rust rounding mode.
    pub(crate) inner: RoundingMode,
}

impl PyRoundingMode {
    /// Build a Python wrapper from a Rust [`RoundingMode`].
    pub(crate) fn from_inner(inner: RoundingMode) -> Self {
        Self { inner }
    }
}

typed_or_label!(
    pub(crate) fn extract_rounding_mode -> RoundingMode,
    PyRoundingMode,
    "RoundingMode or its lowercase name (e.g. 'bankers')",
    |label| label.parse().map_err(core_to_py)
);

label_enum!(PyRoundingMode, RoundingMode, "RoundingMode", module = "finstack_quant.core.config", from_name, {
    BANKERS => Bankers,
    MIDPOINT_AWAY_FROM_ZERO => MidpointAwayFromZero,
    TOWARD_ZERO => TowardZero,
    FLOOR => Floor,
    CEIL => Ceil,
});
wire_methods!(
    PyRoundingMode,
    RoundingMode,
    "RoundingMode",
    module = "finstack_quant.core.config",
    json_only
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "ToleranceConfig")]
#[pyclass(
    module = "finstack_quant.core.config",
    name = "ToleranceConfig",
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyToleranceConfig {
    /// Underlying Rust tolerance configuration.
    pub(crate) inner: ToleranceConfig,
}

impl PyToleranceConfig {
    /// Build a Python wrapper from a Rust [`ToleranceConfig`].
    pub(crate) fn from_inner(inner: ToleranceConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyToleranceConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "ToleranceConfig.__init__")]
    #[new]
    #[pyo3(signature = (generic_epsilon=None))]
    #[pyo3(text_signature = "(generic_epsilon=None)")]
    fn new(generic_epsilon: Option<f64>) -> PyResult<Self> {
        let defaults = ToleranceConfig::default();
        ToleranceConfig::new(generic_epsilon.unwrap_or(defaults.generic_epsilon))
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "ToleranceConfig(generic_epsilon={:?})",
            self.inner.generic_epsilon
        )
    }
}

crate::bindings::macros::py_getters!(PyToleranceConfig |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "ToleranceConfig.generic_epsilon")]
    generic_epsilon -> f64 = s.inner.generic_epsilon;
});

wire_methods!(
    PyToleranceConfig,
    ToleranceConfig,
    "ToleranceConfig",
    module = "finstack_quant.core.config"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig")]
#[pyclass(
    module = "finstack_quant.core.config",
    name = "FinstackConfig",
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyFinstackConfig {
    /// Underlying Rust configuration.
    pub(crate) inner: FinstackConfig,
}

fn extract_scale(scale: &Bound<'_, PyAny>) -> PyResult<u32> {
    if is_bool_scalar(scale) {
        return Err(type_error("scale must be an integer, not bool"));
    }
    u32::try_from(scale.extract::<i64>()?).map_err(|_| value_error("scale must be in 0..=28"))
}

#[pymethods]
impl PyFinstackConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.__init__")]
    #[new]
    #[pyo3(signature = (rounding_mode=None, tolerances=None))]
    #[pyo3(text_signature = "(rounding_mode=None, tolerances=None)")]
    fn new(
        rounding_mode: Option<&Bound<'_, PyAny>>,
        tolerances: Option<PyRef<PyToleranceConfig>>,
    ) -> PyResult<Self> {
        let mut inner = FinstackConfig::default();
        if let Some(rm) = rounding_mode {
            inner.rounding.mode = Some(extract_rounding_mode(rm)?);
        }
        if let Some(t) = tolerances {
            inner.tolerances = t.inner;
        }
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.output_scale")]
    #[pyo3(text_signature = "($self, currency)")]
    fn output_scale(&self, currency: &Bound<'_, PyAny>) -> PyResult<u32> {
        Ok(self.inner.output_scale(extract_currency(currency)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.ingest_scale")]
    #[pyo3(text_signature = "($self, currency)")]
    fn ingest_scale(&self, currency: &Bound<'_, PyAny>) -> PyResult<Option<u32>> {
        Ok(self.inner.ingest_scale(extract_currency(currency)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.with_rounding_mode")]
    #[pyo3(signature = (mode))]
    fn with_rounding_mode(&self, mode: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        Ok(Self {
            inner: self
                .inner
                .with_rounding_mode(mode.map(extract_rounding_mode).transpose()?),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.with_output_scale")]
    fn with_output_scale(
        &self,
        currency: &Bound<'_, PyAny>,
        scale: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let scale = extract_scale(scale)?;
        self.inner
            .with_output_scale(extract_currency(currency)?, scale)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.with_ingest_scale")]
    fn with_ingest_scale(
        &self,
        currency: &Bound<'_, PyAny>,
        scale: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let scale = extract_scale(scale)?;
        self.inner
            .with_ingest_scale(extract_currency(currency)?, scale)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.patch_extension")]
    fn patch_extension(
        &mut self,
        py: Python<'_>,
        key: &str,
        patch: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.inner
            .patch_extension(key, py_to_serde(py, patch, "extension patch")?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.output_scale_overrides")]
    #[pyo3(text_signature = "($self)")]
    fn output_scale_overrides(&self) -> BTreeMap<String, u32> {
        self.inner
            .output_scale_overrides()
            .iter()
            .map(|(ccy, scale)| (ccy.to_string(), *scale))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.ingest_scale_overrides")]
    #[pyo3(text_signature = "($self)")]
    fn ingest_scale_overrides(&self) -> BTreeMap<String, u32> {
        self.inner
            .ingest_scale_overrides()
            .iter()
            .map(|(ccy, scale)| (ccy.to_string(), *scale))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.set_extension")]
    #[pyo3(text_signature = "($self, key, value)")]
    fn set_extension(
        &mut self,
        py: Python<'_>,
        key: &str,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let value = py_to_serde::<serde_json::Value>(py, value, "config extension")?;
        self.inner.set_extension(key, value).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.remove_extension")]
    #[pyo3(text_signature = "($self, key)")]
    fn remove_extension(&mut self, key: &str) -> bool {
        self.inner.remove_extension(key)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.extension_keys")]
    #[pyo3(text_signature = "($self)")]
    fn extension_keys(&self) -> Vec<String> {
        self.inner.extension_keys().map(str::to_string).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.get_extension")]
    #[pyo3(text_signature = "($self, key)")]
    fn get_extension<'py>(
        &self,
        py: Python<'py>,
        key: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_extension(key)
            .map(|value| crate::bindings::json_bridge::serde_to_py(py, value))
            .transpose()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(rhs) = other.extract::<PyRef<'_, PyFinstackConfig>>() else {
            return Ok(false);
        };
        Ok(self.inner == rhs.inner)
    }

    fn __repr__(&self) -> String {
        format!(
            "FinstackConfig(rounding_mode={:?}, output_scale_overrides={}, ingest_scale_overrides={}, extensions={})",
            self.inner.rounding.mode.map(|mode| mode.to_string()),
            self.inner.rounding.output_scale.get_overrides().len(),
            self.inner.rounding.ingest_scale.get_overrides().len(),
            self.inner.extensions.keys().count()
        )
    }
}

crate::bindings::macros::py_getters!(PyFinstackConfig |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.rounding_mode")]
    rounding_mode -> Option<PyRoundingMode> = s.inner.rounding_mode().map(PyRoundingMode::from_inner);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.tolerances")]
    tolerances -> PyToleranceConfig = PyToleranceConfig::from_inner(s.inner.tolerances);
});

wire_methods!(
    PyFinstackConfig,
    FinstackConfig,
    "FinstackConfig",
    module = "finstack_quant.core.config"
);

/// Register the `finstack_quant.core.config` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "config")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "__module__"),
    )?;

    m.add_class::<PyRoundingMode>()?;
    m.add_class::<PyToleranceConfig>()?;
    m.add_class::<PyFinstackConfig>()?;
    let all = PyList::new(py, ["FinstackConfig", "RoundingMode", "ToleranceConfig"])?;
    m.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
