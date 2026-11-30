//! Performing and lifetime ECL exposure, bucket, scenario, and calculation bindings.

use super::staging::{PyQualitativeFlags, PyStage, extract_stage};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis as rust_ecl;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure")]
#[pyclass(
    name = "Exposure",
    module = "finstack_quant.statements_analytics",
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
        text_signature = "(*, id, ead, lgd, eir, remaining_maturity_years, days_past_due=0, undrawn=0.0, ccf=0.75, current_rating=None, origination_rating=None, qualitative_flags=..., previous_stage=None, consecutive_performing_periods=0, ead_schedule=None, segments=[])"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::module_utils::fields_from_py(py, fields, "Exposure")?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.id")]
    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[setter]
    fn set_id(&mut self, id: String) {
        self.inner.id = id;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.ead")]
    #[getter]
    fn ead(&self) -> f64 {
        self.inner.ead
    }

    #[setter]
    fn set_ead(&mut self, ead: f64) {
        self.inner.ead = ead;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.undrawn")]
    #[getter]
    fn undrawn(&self) -> f64 {
        self.inner.undrawn
    }

    #[setter]
    fn set_undrawn(&mut self, undrawn: f64) {
        self.inner.undrawn = undrawn;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.ccf")]
    #[getter]
    fn ccf(&self) -> f64 {
        self.inner.ccf
    }

    #[setter]
    fn set_ccf(&mut self, ccf: f64) {
        self.inner.ccf = ccf;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.lgd")]
    #[getter]
    fn lgd(&self) -> f64 {
        self.inner.lgd
    }

    #[setter]
    fn set_lgd(&mut self, lgd: f64) {
        self.inner.lgd = lgd;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.eir")]
    #[getter]
    fn eir(&self) -> f64 {
        self.inner.eir
    }

    #[setter]
    fn set_eir(&mut self, eir: f64) {
        self.inner.eir = eir;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.remaining_maturity_years")]
    #[getter]
    fn remaining_maturity_years(&self) -> f64 {
        self.inner.remaining_maturity_years
    }

    #[setter]
    fn set_remaining_maturity_years(&mut self, years: f64) {
        self.inner.remaining_maturity_years = years;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.days_past_due")]
    #[getter]
    fn days_past_due(&self) -> u32 {
        self.inner.days_past_due
    }

    #[setter]
    fn set_days_past_due(&mut self, days_past_due: u32) {
        self.inner.days_past_due = days_past_due;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.current_rating")]
    #[getter]
    fn current_rating(&self) -> Option<&str> {
        self.inner.current_rating.as_deref()
    }

    #[setter]
    fn set_current_rating(&mut self, rating: Option<String>) {
        self.inner.current_rating = rating;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.origination_rating")]
    #[getter]
    fn origination_rating(&self) -> Option<&str> {
        self.inner.origination_rating.as_deref()
    }

    #[setter]
    fn set_origination_rating(&mut self, rating: Option<String>) {
        self.inner.origination_rating = rating;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.qualitative_flags")]
    #[getter]
    fn qualitative_flags(&self) -> PyQualitativeFlags {
        PyQualitativeFlags {
            inner: self.inner.qualitative_flags.clone(),
        }
    }

    #[setter]
    fn set_qualitative_flags(&mut self, flags: PyQualitativeFlags) {
        self.inner.qualitative_flags = flags.inner;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.previous_stage")]
    #[getter]
    fn previous_stage<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyStage>>> {
        self.inner
            .previous_stage
            .map(|stage| PyStage::from_inner(py, stage))
            .transpose()
    }

    #[setter]
    fn set_previous_stage(&mut self, stage: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        self.inner.previous_stage = stage.map(extract_stage).transpose()?;
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.consecutive_performing_periods")]
    #[getter]
    fn consecutive_performing_periods(&self) -> u32 {
        self.inner.consecutive_performing_periods
    }

    #[setter]
    fn set_consecutive_performing_periods(&mut self, periods: u32) {
        self.inner.consecutive_performing_periods = periods;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.ead_schedule")]
    #[getter]
    fn ead_schedule(&self) -> Option<Vec<(f64, f64)>> {
        self.inner.ead_schedule.clone()
    }

    #[setter]
    fn set_ead_schedule(&mut self, schedule: Option<Vec<(f64, f64)>>) {
        self.inner.ead_schedule = schedule;
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "Exposure.segments")]
    #[getter]
    fn segments(&self) -> Vec<String> {
        self.inner.segments.clone()
    }

    #[setter]
    fn set_segments(&mut self, segments: Vec<String>) {
        self.inner.segments = segments;
    }
}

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
    from_py_object
)]
#[derive(Clone)]
pub struct PyEclResult {
    pub(crate) inner: rust_ecl::EclResult,
}

py_getters!(PyEclResult("EclResult", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    exposure_id -> &str = &s.inner.exposure_id;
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

py_py_getters!(PyEclResult("EclResult", module = "finstack_quant.statements_analytics._ecl.model") |s, py, 'py| {
    stage -> PyResult<Bound<'py, PyStage>> = PyStage::from_inner(py, s.inner.stage);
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
    inner: rust_ecl::EclScenario,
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
    weighted_allowance -> Option<f64> = match &s.inner.measurement {
        rust_ecl::EclScenarioMeasurement::Measured {
            weighted_allowance, ..
        } => Some(*weighted_allowance),
        rust_ecl::EclScenarioMeasurement::ZeroWeight => Some(0.0),
        rust_ecl::EclScenarioMeasurement::Unavailable { .. } => None,
    };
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
    from_py_object
)]
#[derive(Clone)]
pub struct PyWeightedEclResult {
    pub(crate) inner: rust_ecl::WeightedEclResult,
}

py_getters!(PyWeightedEclResult("WeightedEclResult", module = "finstack_quant.statements_analytics._ecl.model") |s| {
    exposure_id -> &str = &s.inner.exposure_id;
    ecl -> Option<f64> = s.inner.ecl;
    scenario_breakdown -> Vec<PyEclScenarioOutcome> = s
        .inner
        .scenario_breakdown
        .iter()
        .cloned()
        .map(|inner| PyEclScenarioOutcome { inner })
        .collect();
});

py_py_getters!(PyWeightedEclResult("WeightedEclResult", module = "finstack_quant.statements_analytics._ecl.model") |s, py, 'py| {
    stage -> PyResult<Bound<'py, PyStage>> = PyStage::from_inner(py, s.inner.stage);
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

wire_methods!(
    PyWeightedEclResult,
    rust_ecl::WeightedEclResult,
    "WeightedEclResult",
    module = "finstack_quant.statements_analytics._ecl.model"
);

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

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "compute_ecl")]
#[pyfunction]
#[pyo3(signature = (exposure, pd_schedule, stage, bucket_width_years=None))]
pub(super) fn compute_ecl(
    py: Python<'_>,
    exposure: &PyExposure,
    pd_schedule: Vec<(f64, f64)>,
    stage: &Bound<'_, PyAny>,
    bucket_width_years: Option<f64>,
) -> PyResult<PyWeightedEclResult> {
    let stage = extract_stage(stage)?;
    let exposure = &exposure.inner;
    let inner = py
        .detach(move || rust_ecl::compute_ecl(exposure, stage, pd_schedule, bucket_width_years))
        .map_err(core_to_py)?;
    Ok(PyWeightedEclResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.model", "compute_ecl_weighted")]
#[pyfunction]
#[pyo3(signature = (exposure, scenarios, stage, bucket_width_years=None))]
pub(super) fn compute_ecl_weighted(
    py: Python<'_>,
    exposure: &PyExposure,
    scenarios: Vec<PyEclScenario>,
    stage: &Bound<'_, PyAny>,
    bucket_width_years: Option<f64>,
) -> PyResult<PyWeightedEclResult> {
    let stage = extract_stage(stage)?;
    let exposure = &exposure.inner;
    let scenarios = scenarios
        .into_iter()
        .map(|scenario| scenario.inner)
        .collect::<Vec<_>>();
    let inner = py
        .detach(move || {
            rust_ecl::compute_ecl_weighted(exposure, stage, &scenarios, bucket_width_years)
        })
        .map_err(core_to_py)?;
    Ok(PyWeightedEclResult { inner })
}
