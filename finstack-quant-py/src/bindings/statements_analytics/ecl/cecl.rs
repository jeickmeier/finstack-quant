//! US GAAP CECL (ASC 326) configuration, result, and calculation bindings.

use super::model::{PyEclScenario, PyExposure};
use crate::bindings::macros::{py_getters, serde_getters, serde_repr, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis as rust_ecl;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.cecl", "CeclConfig")]
#[pyclass(
    name = "CeclConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub(super) struct PyCeclConfig {
    inner: rust_ecl::CeclConfig,
}

#[pymethods]
impl PyCeclConfig {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, bucket_width_years=0.25, forecast_horizon_years=2.0, reversion_method='immediate', historical_annual_pd=0.02, impaired_dpd_threshold=90, impaired_qualitative_triggers_enabled=True, impaired_time_to_recovery_years=1.0, discount_expected_losses=True, methodology='pd_lgd_ead', warm_annual_loss_rate=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: rust_ecl::CeclConfig =
            crate::bindings::json_bridge::fields_from_py(py, fields, "CeclConfig")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

py_getters!(PyCeclConfig("CeclConfig", module = "finstack_quant.statements_analytics._ecl.cecl") |s| {
    bucket_width_years -> f64 = s.inner.bucket_width_years;
    forecast_horizon_years -> f64 = s.inner.forecast_horizon_years;
    historical_annual_pd -> f64 = s.inner.historical_annual_pd;
    impaired_dpd_threshold -> u32 = s.inner.impaired_dpd_threshold;
    impaired_qualitative_triggers_enabled -> bool = s.inner.impaired_qualitative_triggers_enabled;
    impaired_time_to_recovery_years -> f64 = s.inner.impaired_time_to_recovery_years;
    discount_expected_losses -> bool = s.inner.discount_expected_losses;
    methodology -> PyResult<String> = crate::bindings::extract::label(&s.inner.methodology);
    warm_annual_loss_rate -> Option<f64> = s.inner.warm_annual_loss_rate;
});

serde_getters!(
    PyCeclConfig(
        "CeclConfig",
        module = "finstack_quant.statements_analytics._ecl.cecl"
    ) | s
        | {
            reversion_method = &s.inner.reversion_method;
        }
);

serde_repr!(PyCeclConfig, "CeclConfig", field_order);
wire_methods!(
    PyCeclConfig,
    rust_ecl::CeclConfig,
    "CeclConfig",
    module = "finstack_quant.statements_analytics._ecl.cecl",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.cecl", "CeclResult")]
#[pyclass(
    name = "CeclResult",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub(super) struct PyCeclResult {
    inner: rust_ecl::CeclResult,
}

py_getters!(PyCeclResult("CeclResult", module = "finstack_quant.statements_analytics._ecl.cecl") |s| {
    exposure_id -> &str = &s.inner.exposure_id;
    ecl -> f64 = s.inner.ecl;
    horizon -> f64 = s.inner.horizon;
    methodology -> PyResult<String> = crate::bindings::extract::label(&s.inner.methodology);
});

serde_repr!(PyCeclResult, "CeclResult");
wire_methods!(
    PyCeclResult,
    rust_ecl::CeclResult,
    "CeclResult",
    module = "finstack_quant.statements_analytics._ecl.cecl"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.cecl", "compute_cecl")]
#[pyfunction]
#[pyo3(signature = (exposure, scenarios, config=None))]
pub(super) fn compute_cecl(
    py: Python<'_>,
    exposure: &PyExposure,
    scenarios: Vec<PyEclScenario>,
    config: Option<&PyCeclConfig>,
) -> PyResult<PyCeclResult> {
    let exposure = &exposure.inner;
    let scenarios = scenarios
        .into_iter()
        .map(|scenario| scenario.inner)
        .collect::<Vec<_>>();
    let config = config.map_or_else(rust_ecl::CeclConfig::default, |c| c.inner.clone());
    let inner = py
        .detach(move || rust_ecl::compute_cecl(exposure, &scenarios, &config))
        .map_err(core_to_py)?;
    Ok(PyCeclResult { inner })
}
