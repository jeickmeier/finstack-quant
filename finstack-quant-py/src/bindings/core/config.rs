//! Python bindings for `finstack_quant_core::config`.

use std::collections::BTreeMap;

use crate::bindings::core::currency::extract_currency;
use crate::bindings::extract::extract_scale;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{label_enum, typed_or_label, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_core::config::{FinstackConfig, RoundingMode};
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "RoundingMode")]
#[pyclass(
    module = "finstack_quant.core.config",
    name = "RoundingMode",
    frozen,
    eq,
    hash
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

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig")]
#[pyclass(module = "finstack_quant.core.config", name = "FinstackConfig", eq)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyFinstackConfig {
    /// Underlying Rust configuration.
    pub(crate) inner: FinstackConfig,
}

#[pymethods]
impl PyFinstackConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.__init__")]
    #[new]
    #[pyo3(signature = (rounding_mode=None))]
    #[pyo3(text_signature = "(rounding_mode=None)")]
    fn new(rounding_mode: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        let mut inner = FinstackConfig::default();
        if let Some(rm) = rounding_mode {
            inner = inner
                .with_rounding_mode(Some(extract_rounding_mode(rm)?))
                .map_err(core_to_py)?;
        }
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.get_output_scale")]
    #[pyo3(text_signature = "($self, currency)")]
    fn get_output_scale(&self, currency: &Bound<'_, PyAny>) -> PyResult<u32> {
        Ok(self.inner.get_output_scale(extract_currency(currency)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.get_ingest_scale")]
    #[pyo3(text_signature = "($self, currency)")]
    fn get_ingest_scale(&self, currency: &Bound<'_, PyAny>) -> PyResult<Option<u32>> {
        Ok(self.inner.get_ingest_scale(extract_currency(currency)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.with_rounding_mode")]
    #[pyo3(signature = (mode))]
    fn with_rounding_mode(&self, mode: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        Ok(Self {
            inner: self
                .inner
                .with_rounding_mode(mode.map(extract_rounding_mode).transpose()?)
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.with_output_scale")]
    fn with_output_scale(
        &self,
        currency: &Bound<'_, PyAny>,
        scale: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let scale = extract_scale(scale, "scale")?;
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
        let scale = extract_scale(scale, "scale")?;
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
        crate::bindings::json_bridge::opt_serde_to_py(py, self.inner.get_extension(key))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.config", "FinstackConfig.get_rounding_mode")]
    fn get_rounding_mode(&self) -> Option<PyRoundingMode> {
        self.inner
            .get_rounding_mode()
            .map(PyRoundingMode::from_inner)
    }

    fn __repr__(&self) -> String {
        format!(
            "FinstackConfig(rounding_mode={:?}, output_scale_overrides={}, ingest_scale_overrides={}, extensions={})",
            self.inner.get_rounding_mode().map(|mode| mode.to_string()),
            self.inner.output_scale_overrides().len(),
            self.inner.ingest_scale_overrides().len(),
            self.inner.extensions.keys().count()
        )
    }
}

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
    m.add_class::<PyFinstackConfig>()?;
    let all = PyList::new(py, ["FinstackConfig", "RoundingMode"])?;
    m.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
