//! Performing and lifetime ECL exposure, bucket, scenario, and calculation bindings.

use super::staging::{PyQualitativeFlags, PyStage, extract_stage};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::models::credit::lgd::PyDownturnLgd;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis as rust_ecl;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure")]
#[pyclass(
    name = "Exposure",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyExposure {
    pub(crate) inner: rust_ecl::Exposure,
}

#[pymethods]
impl PyExposure {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, id, currency, ead, lgd, eir, remaining_maturity_years, days_past_due=0, undrawn=0.0, ccf=0.75, current_rating=None, origination_rating=None, qualitative_flags=..., previous_stage=None, consecutive_performing_periods=0, ead_schedule=None, segments=[])"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::json_bridge::fields_from_py(py, fields, "Exposure")?,
        })
    }
}

py_getters!(PyExposure("Exposure", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    id -> &str = &s.inner.id;
    currency -> String = s.inner.currency.to_string();
    ead -> f64 = s.inner.ead;
    undrawn -> f64 = s.inner.undrawn;
    ccf -> f64 = s.inner.ccf;
    lgd -> f64 = s.inner.lgd;
    eir -> f64 = s.inner.eir;
    remaining_maturity_years -> f64 = s.inner.remaining_maturity_years;
    days_past_due -> u32 = s.inner.days_past_due;
    current_rating -> Option<&str> = s.inner.current_rating.as_deref();
    origination_rating -> Option<&str> = s.inner.origination_rating.as_deref();
    qualitative_flags -> PyQualitativeFlags = PyQualitativeFlags {
        inner: s.inner.qualitative_flags.clone(),
    };
    consecutive_performing_periods -> u32 = s.inner.consecutive_performing_periods;
    ead_schedule -> Option<Vec<(f64, f64)>> = s.inner.ead_schedule.clone();
    segments -> Vec<String> = s.inner.segments.clone();
    previous_stage -> Option<PyStage> = s.inner.previous_stage.map(PyStage::from_inner);
});

serde_repr!(PyExposure, "Exposure");

impl PyExposure {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

wire_methods!(
    PyExposure,
    rust_ecl::Exposure,
    "Exposure",
    module = "finstack_quant.statements_analytics._ecl.model"
);

tabular_methods!(
    PyExposure,
    "Exposure",
    module = "finstack_quant.statements_analytics._ecl.model"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "EclBucket")]
#[pyclass(
    name = "EclBucket",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyEclBucket {
    pub(crate) inner: rust_ecl::EclBucket,
}

py_getters!(PyEclBucket("EclBucket", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    t_start -> f64 = s.inner.t_start;
    t_end -> f64 = s.inner.t_end;
    marginal_pd -> f64 = s.inner.marginal_pd;
    lgd -> f64 = s.inner.lgd;
    ead -> f64 = s.inner.ead;
    discount_factor -> f64 = s.inner.discount_factor;
    ecl -> f64 = s.inner.ecl;
});

wire_methods!(
    PyEclBucket,
    rust_ecl::EclBucket,
    "EclBucket",
    module = "finstack_quant.statements_analytics._ecl.model"
);

serde_repr!(PyEclBucket, "EclBucket");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "EclResult")]
#[pyclass(
    name = "EclResult",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyEclResult {
    pub(crate) inner: rust_ecl::EclResult,
}

py_getters!(PyEclResult("EclResult", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    exposure_id -> &str = &s.inner.exposure_id;
    currency -> String = s.inner.currency.to_string();
    stage -> PyStage = PyStage::from_inner(s.inner.stage);
    ecl -> f64 = s.inner.ecl;
    horizon -> f64 = s.inner.horizon;
    buckets -> Vec<PyEclBucket> = s
        .inner
        .buckets
        .iter()
        .cloned()
        .map(|inner| PyEclBucket { inner })
        .collect();
});

serde_getters!(
    PyEclResult(
        "EclResult",
        module = "finstack_quant.statements_analytics._ecl.model"
    ) | s
        | {
            meta = &s.inner.meta;
        }
);

serde_repr!(PyEclResult, "EclResult");

wire_methods!(
    PyEclResult,
    rust_ecl::EclResult,
    "EclResult",
    module = "finstack_quant.statements_analytics._ecl.model"
);

impl PyEclResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyEclResult,
    "EclResult",
    module = "finstack_quant.statements_analytics._ecl.model"
);

#[pyclass(
    name = "EclScenario",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "EclScenario")]
#[derive(Clone)]
pub(super) struct PyEclScenario {
    pub(super) inner: rust_ecl::EclScenario,
}

serde_repr!(PyEclScenario, "EclScenario");

#[pymethods]
impl PyEclScenario {
    #[new]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "EclScenario.__init__")]
    #[pyo3(signature = (*, id, weight, pd_schedule=None, lgd_override=None))]
    fn new(
        id: String,
        weight: &Bound<'_, PyAny>,
        pd_schedule: Option<Vec<(f64, f64)>>,
        lgd_override: Option<f64>,
    ) -> PyResult<Self> {
        let weight = crate::bindings::core::money::extract_exact_decimal(
            weight,
            "weight must be a decimal probability",
        )?;
        Ok(Self {
            inner: rust_ecl::EclScenario {
                id,
                weight: finstack_quant_core::wire::DecimalWire(weight),
                pd_schedule,
                lgd_override,
            },
        })
    }
}

py_getters!(PyEclScenario("EclScenario", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    id -> &str = &s.inner.id;
    pd_schedule -> Option<Vec<(f64, f64)>> = s.inner.pd_schedule.clone();
    lgd_override -> Option<f64> = s.inner.lgd_override;
});

py_py_getters!(PyEclScenario("EclScenario", module = "finstack_quant.statements_analytics._ecl.model") |s, py, 'py| {
    weight -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.weight.0);
});

wire_methods!(
    PyEclScenario,
    rust_ecl::EclScenario,
    "EclScenario",
    module = "finstack_quant.statements_analytics._ecl.model"
);

#[pyclass(
    name = "EclScenarioOutcome",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "EclScenarioOutcome")]
#[derive(Clone)]
pub(super) struct PyEclScenarioOutcome {
    inner: rust_ecl::EclScenarioOutcome,
}

serde_repr!(PyEclScenarioOutcome, "EclScenarioOutcome");

py_getters!(PyEclScenarioOutcome("EclScenarioOutcome", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    id -> &str = &s.inner.id;
    lgd_override -> Option<f64> = s.inner.lgd_override;
    status -> &str = match &s.inner.measurement {
        rust_ecl::EclScenarioMeasurement::Measured { .. } => "measured",
        rust_ecl::EclScenarioMeasurement::Unavailable { .. } => "unavailable",
        rust_ecl::EclScenarioMeasurement::ZeroWeight => "zero_weight",
    };
    result -> Option<PyEclResult> = match &s.inner.measurement {
        rust_ecl::EclScenarioMeasurement::Measured { result, .. } => Some(PyEclResult {
            inner: result.as_ref().clone(),
        }),
        _ => None,
    };
    weighted_allowance -> Option<f64> = s.inner.weighted_allowance();
    reason -> Option<&str> = match &s.inner.measurement {
        rust_ecl::EclScenarioMeasurement::Unavailable { reason } => Some(reason),
        _ => None,
    };
});

py_py_getters!(PyEclScenarioOutcome("EclScenarioOutcome", module = "finstack_quant.statements_analytics._ecl.model") |s, py, 'py| {
    weight -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.weight.0);
});

wire_methods!(
    PyEclScenarioOutcome,
    rust_ecl::EclScenarioOutcome,
    "EclScenarioOutcome",
    module = "finstack_quant.statements_analytics._ecl.model"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "WeightedEclResult")]
#[pyclass(
    name = "WeightedEclResult",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyWeightedEclResult {
    pub(crate) inner: rust_ecl::WeightedEclResult,
}

py_getters!(PyWeightedEclResult("WeightedEclResult", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    exposure_id -> &str = &s.inner.exposure_id;
    currency -> String = s.inner.currency.to_string();
    stage -> PyStage = PyStage::from_inner(s.inner.stage);
    ecl -> Option<f64> = s.inner.ecl;
    scenario_breakdown -> Vec<PyEclScenarioOutcome> = s
        .inner
        .scenario_breakdown
        .iter()
        .cloned()
        .map(|inner| PyEclScenarioOutcome { inner })
        .collect();
});

serde_getters!(
    PyWeightedEclResult(
        "WeightedEclResult",
        module = "finstack_quant.statements_analytics._ecl.model"
    ) | s
        | {
            meta = &s.inner.meta;
        }
);

serde_repr!(PyWeightedEclResult, "WeightedEclResult");

plot_accessor!(
    PyWeightedEclResult,
    "WeightedEclResult",
    module = "finstack_quant.statements_analytics._ecl.model"
);

wire_methods!(
    PyWeightedEclResult,
    rust_ecl::WeightedEclResult,
    "WeightedEclResult",
    module = "finstack_quant.statements_analytics._ecl.model"
);

#[pymethods]
impl PyWeightedEclResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "WeightedEclResult.to_scenarios_table")]
    fn to_scenarios_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_scenarios_table().map_err(core_to_py)?)
    }
}

impl PyWeightedEclResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyWeightedEclResult,
    "WeightedEclResult",
    module = "finstack_quant.statements_analytics._ecl.model"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "EclConfig")]
#[pyclass(
    name = "EclConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub(super) struct PyEclConfig {
    inner: rust_ecl::EclConfig,
}

#[pymethods]
impl PyEclConfig {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, bucket_width_years=0.25, lgd_type='point_in_time', ttc_lgd=None, downturn_lgd=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: rust_ecl::EclConfig =
            crate::bindings::json_bridge::fields_from_py(py, fields, "EclConfig")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

py_getters!(PyEclConfig("EclConfig", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    bucket_width_years -> f64 = s.inner.bucket_width_years;
    lgd_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.lgd_type);
    ttc_lgd -> Option<f64> = s.inner.ttc_lgd;
    downturn_lgd -> Option<PyDownturnLgd> = s.inner.downturn_lgd.map(|inner| PyDownturnLgd { inner });
});

serde_repr!(PyEclConfig, "EclConfig", field_order);
wire_methods!(
    PyEclConfig,
    rust_ecl::EclConfig,
    "EclConfig",
    module = "finstack_quant.statements_analytics._ecl.model",
    validate
);

fn ecl_config(config: Option<&PyEclConfig>) -> rust_ecl::EclConfig {
    config.map_or_else(rust_ecl::EclConfig::default, |c| c.inner.clone())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "compute_ecl")]
#[pyfunction]
#[pyo3(signature = (exposure, pd_schedule, stage, config=None))]
pub(super) fn compute_ecl(
    py: Python<'_>,
    exposure: &PyExposure,
    pd_schedule: Vec<(f64, f64)>,
    stage: &Bound<'_, PyAny>,
    config: Option<&PyEclConfig>,
) -> PyResult<PyWeightedEclResult> {
    let stage = extract_stage(stage)?;
    let exposure = &exposure.inner;
    let config = ecl_config(config);
    let inner = py
        .detach(move || rust_ecl::compute_ecl(exposure, stage, pd_schedule, &config))
        .map_err(core_to_py)?;
    Ok(PyWeightedEclResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "compute_ecl_weighted")]
#[pyfunction]
#[pyo3(signature = (exposure, scenarios, stage, config=None))]
pub(super) fn compute_ecl_weighted(
    py: Python<'_>,
    exposure: &PyExposure,
    scenarios: Vec<PyEclScenario>,
    stage: &Bound<'_, PyAny>,
    config: Option<&PyEclConfig>,
) -> PyResult<PyWeightedEclResult> {
    let stage = extract_stage(stage)?;
    let exposure = &exposure.inner;
    let config = ecl_config(config);
    let scenarios = scenarios
        .into_iter()
        .map(|scenario| scenario.inner)
        .collect::<Vec<_>>();
    let inner = py
        .detach(move || rust_ecl::compute_ecl_weighted(exposure, stage, &scenarios, &config))
        .map_err(core_to_py)?;
    Ok(PyWeightedEclResult { inner })
}
