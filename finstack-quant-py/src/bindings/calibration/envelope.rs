//! Typed calibration-envelope authoring: steps, plans and envelopes.
//!
//! Every wrapper holds the canonical Rust value; constructors assemble the
//! serde wire shape and let the Rust deserializer validate it, so the binding
//! never re-implements field rules.

use super::config::extract_config;
use super::quotes::extract_market_datum;
use super::step_params;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::wire_methods;
use crate::bindings::module_utils::py_to_json_value;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, serde_json_to_py};
use finstack_quant_calibration::api::market_datum::MarketDatum;
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep,
};
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use serde_json::Value;

/// Deserialize a JSON object into `T` with a labelled error.
pub(crate) fn from_value<T: serde::de::DeserializeOwned>(value: Value, label: &str) -> PyResult<T> {
    serde_json::from_value(value).map_err(|e| serde_json_to_py(e, &format!("invalid {label}")))
}

fn extract_market_data(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<Vec<MarketDatum>> {
    obj.try_iter()?
        .map(|item| extract_market_datum(py, &item?))
        .collect()
}

fn extract_prior_market(
    py: Python<'_>,
    obj: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<PriorMarketObject>> {
    let Some(obj) = obj else {
        return Ok(Vec::new());
    };
    obj.try_iter()?
        .map(|item| {
            let value = py_to_json_value(py, &item?, "prior market object")?;
            from_value(value, "prior market object (expected {\"kind\": ..., ...})")
        })
        .collect()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationStep")]
#[pyclass(
    name = "CalibrationStep",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationStep {
    pub(crate) inner: CalibrationStep,
}

impl PyCalibrationStep {
    pub(crate) fn from_inner(inner: CalibrationStep) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCalibrationStep {
    #[doc = pydoc!("finstack_quant.calibration._envelope", "CalibrationStep.__init__")]
    #[new]
    #[pyo3(signature = (id, params, quote_set=None))]
    fn new(id: &str, params: &Bound<'_, PyAny>, quote_set: Option<&str>) -> PyResult<Self> {
        CalibrationStep::new(id, step_params::extract(params)?, quote_set)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.calibration._envelope", "CalibrationStep.params")]
    #[getter]
    fn params<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.params)
    }

    fn __repr__(&self) -> String {
        format!(
            "CalibrationStep(id={:?}, kind={:?}, quote_set={:?})",
            self.inner.id,
            self.inner.params.kind_str(),
            self.inner.quote_set,
        )
    }
}

crate::bindings::macros::py_getters!(PyCalibrationStep |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationStep.id")]
    id -> String = s.inner.id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationStep.quote_set")]
    quote_set -> String = s.inner.quote_set.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationStep.kind")]
    kind -> String = s.inner.params.kind_str().to_string();
});

wire_methods!(
    PyCalibrationStep,
    CalibrationStep,
    "CalibrationStep",
    module = "finstack_quant.calibration._envelope"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan")]
#[pyclass(
    name = "CalibrationPlan",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationPlan {
    pub(crate) inner: CalibrationPlan,
}

impl PyCalibrationPlan {
    pub(crate) fn from_inner(inner: CalibrationPlan) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCalibrationPlan {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan.__init__")]
    #[new]
    #[pyo3(signature = (steps, id = CalibrationPlan::DEFAULT_ID, description = None, settings = None, quote_sets = None))]
    #[pyo3(text_signature = "(steps, id='plan', description=None, settings=None, quote_sets=None)")]
    fn new(
        py: Python<'_>,
        steps: Vec<PyRef<'_, PyCalibrationStep>>,
        id: &str,
        description: Option<String>,
        settings: Option<&Bound<'_, PyAny>>,
        quote_sets: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let settings = extract_config(py, settings)?;
        let mut sets: IndexMap<String, Vec<finstack_quant_calibration::quotes::QuoteId>> =
            IndexMap::new();
        if let Some(quote_sets) = quote_sets {
            for (name, ids) in quote_sets.iter() {
                let name: String = name.extract()?;
                let ids: Vec<String> = ids.extract()?;
                sets.insert(
                    name,
                    ids.into_iter()
                        .map(finstack_quant_calibration::quotes::QuoteId::new)
                        .collect(),
                );
            }
        }
        let steps = steps.iter().map(|step| step.inner.clone()).collect();
        Ok(Self::from_inner(CalibrationPlan {
            id: id.to_string(),
            description,
            settings,
            quote_sets: sets,
            steps,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan.steps")]
    #[getter]
    fn steps(&self) -> Vec<PyCalibrationStep> {
        self.inner
            .steps
            .iter()
            .cloned()
            .map(PyCalibrationStep::from_inner)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan.quote_sets")]
    #[getter]
    fn quote_sets<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (name, ids) in &self.inner.quote_sets {
            let list: Vec<&str> = ids.iter().map(|id| id.as_str()).collect();
            dict.set_item(name, PyList::new(py, list)?)?;
        }
        Ok(dict)
    }

    fn __repr__(&self) -> String {
        format!(
            "CalibrationPlan(id={:?}, steps={:?}, quote_sets={})",
            self.inner.id,
            self.step_ids(),
            self.inner.quote_sets.len(),
        )
    }
}

crate::bindings::macros::py_getters!(PyCalibrationPlan |wrapper| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan.id")]
    id -> String = wrapper.inner.id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan.description")]
    description -> Option<String> = wrapper.inner.description.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan.step_ids")]
    step_ids -> Vec<String> = wrapper.inner.step_ids();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationPlan.settings")]
    settings -> super::config::PyCalibrationConfig = super::config::PyCalibrationConfig::from_inner(wrapper.inner.settings.clone());
});

wire_methods!(
    PyCalibrationPlan,
    CalibrationPlan,
    "CalibrationPlan",
    module = "finstack_quant.calibration._envelope"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope")]
#[pyclass(
    name = "CalibrationEnvelope",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCalibrationEnvelope {
    pub(crate) inner: CalibrationEnvelope,
}

impl PyCalibrationEnvelope {
    pub(crate) fn from_inner(inner: CalibrationEnvelope) -> Self {
        Self { inner }
    }

    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner))
            .map_err(|error| serde_json_to_py(error, "failed to serialize CalibrationEnvelope"))
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        super::execute::parse_envelope(py, json).map(Self::from_inner)
    }
}

#[pymethods]
impl PyCalibrationEnvelope {
    #[doc = pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.without_quote")]
    fn without_quote(&self, quote_id: &str) -> PyResult<Self> {
        self.inner
            .without_quote(quote_id)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.bump_quotes_bp")]
    #[pyo3(signature=(bp, *, quote_set=None))]
    fn bump_quotes_bp(&self, bp: f64, quote_set: Option<&str>) -> PyResult<Self> {
        self.inner
            .bump_quotes_bp(quote_set, bp)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.__init__")]
    #[new]
    #[pyo3(signature = (plan, market_data, prior_market = None))]
    fn new(
        py: Python<'_>,
        plan: PyRef<'_, PyCalibrationPlan>,
        market_data: &Bound<'_, PyAny>,
        prior_market: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let market_data = extract_market_data(py, market_data)?;
        let prior_market = extract_prior_market(py, prior_market)?;
        Ok(Self::from_inner(CalibrationEnvelope::new(
            plan.inner.clone(),
            market_data,
            prior_market,
        )))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.schema")]
    #[getter]
    fn schema(&self) -> String {
        finstack_quant_calibration::api::schema::CALIBRATION_SCHEMA.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.market_data")]
    #[getter]
    fn market_data<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.market_data)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.prior_market")]
    #[getter]
    fn prior_market<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.prior_market)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.content_hash")]
    fn content_hash(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| self.inner.content_hash()).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "CalibrationEnvelope(plan={:?}, steps={}, market_data={}, prior_market={})",
            self.inner.plan.id,
            self.inner.plan.steps.len(),
            self.inner.market_data.len(),
            self.inner.prior_market.len()
        )
    }
}

crate::bindings::macros::py_getters!(PyCalibrationEnvelope |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._envelope", "CalibrationEnvelope.plan")]
    plan -> PyCalibrationPlan = PyCalibrationPlan::from_inner(s.inner.plan.clone());
});

wire_methods!(
    PyCalibrationEnvelope,
    "CalibrationEnvelope",
    module = "finstack_quant.calibration._envelope",
    encode = encode_json,
    decode = decode_json
);
