//! Python bindings for the credit scorecard extension.
//!
//! Wraps [`finstack_quant_statements_analytics::extensions`] types:
//!
//! - [`PyScorecardMetric`] — single metric definition (name, formula, weight, thresholds).
//! - [`PyScorecardConfig`] — full scorecard configuration (rating scale, metrics, optional minimum rating).
//! - [`PyCreditScorecardExtension`] — extension wrapper exposing `execute()` against a model + statement results.
//! - [`PyScorecardReport`] — execution report (status, message, structured data, warnings, errors).
//!
//! Reports and configs are JSON round-trippable via `to_json`/`from_json`.

use crate::bindings::core::rating_scales::{PyRatingScaleEntry, PyRatingScaleRegistry};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use finstack_quant_statements_analytics::extensions as rust_scorecards;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardMetric")]
#[pyclass(
    name = "ScorecardMetric",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyScorecardMetric {
    pub(crate) inner: rust_scorecards::ScorecardMetric,
}

#[pymethods]
impl PyScorecardMetric {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardMetric.__init__")]
    #[new]
    #[pyo3(signature = (name, formula, weight=1.0, thresholds=None, description=None))]
    fn new(
        py: Python<'_>,
        name: &str,
        formula: &str,
        weight: f64,
        thresholds: Option<&Bound<'_, PyAny>>,
        description: Option<&str>,
    ) -> PyResult<Self> {
        let thresholds: indexmap::IndexMap<String, (f64, f64)> = match thresholds {
            Some(value) => crate::bindings::json_bridge::py_to_serde(py, value, "thresholds")?,
            None => indexmap::IndexMap::new(),
        };
        Ok(Self {
            inner: rust_scorecards::ScorecardMetric {
                name: name.to_string(),
                formula: formula.to_string(),
                weight,
                thresholds,
                description: description.map(str::to_string),
            },
        })
    }
}

py_getters!(PyScorecardMetric("ScorecardMetric", module = "finstack_quant.statements_analytics._scorecards") |s| {
    name -> &str = &s.inner.name;
    formula -> &str = &s.inner.formula;
    weight -> f64 = s.inner.weight;
    description -> Option<&str> = s.inner.description.as_deref();
    thresholds -> std::collections::BTreeMap<String, (f64, f64)> = s
        .inner
        .thresholds
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
});

serde_repr!(PyScorecardMetric, "ScorecardMetric");

wire_methods!(
    PyScorecardMetric,
    rust_scorecards::ScorecardMetric,
    "ScorecardMetric",
    module = "finstack_quant.statements_analytics._scorecards"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardConfig")]
#[pyclass(
    name = "ScorecardConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyScorecardConfig {
    pub(crate) inner: rust_scorecards::ScorecardConfig,
}

#[pymethods]
impl PyScorecardConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardConfig.__init__")]
    #[new]
    #[pyo3(signature = (rating_scale, metrics=Vec::new(), min_rating=None, period=None))]
    fn new(
        rating_scale: &str,
        metrics: Vec<PyScorecardMetric>,
        min_rating: Option<&str>,
        period: Option<&str>,
    ) -> Self {
        Self {
            inner: rust_scorecards::ScorecardConfig {
                rating_scale: rating_scale.to_string(),
                metrics: metrics.into_iter().map(|m| m.inner).collect(),
                min_rating: min_rating.map(str::to_string),
                period: period.map(str::to_string),
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardConfig.validate")]
    fn validate(&self, registry: PyRef<'_, PyRatingScaleRegistry>) -> PyResult<()> {
        self.inner
            .validate(&registry.inner)
            .map_err(crate::errors::statements_to_py)
    }
}

py_getters!(PyScorecardConfig("ScorecardConfig", module = "finstack_quant.statements_analytics._scorecards") |s| {
    rating_scale -> &str = &s.inner.rating_scale;
    min_rating -> Option<&str> = s.inner.min_rating.as_deref();
    period -> Option<&str> = s.inner.period.as_deref();
    metrics -> Vec<PyScorecardMetric> = s
        .inner
        .metrics
        .iter()
        .cloned()
        .map(|inner| PyScorecardMetric { inner })
        .collect();
});

serde_repr!(PyScorecardConfig, "ScorecardConfig");

wire_methods!(
    PyScorecardConfig,
    rust_scorecards::ScorecardConfig,
    "ScorecardConfig",
    module = "finstack_quant.statements_analytics._scorecards"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardReport")]
#[pyclass(
    name = "ScorecardReport",
    module = "finstack_quant.statements_analytics",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyScorecardReport {
    pub(crate) inner: rust_scorecards::ScorecardReport,
}

#[pymethods]
impl PyScorecardReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardReport.to_metric_scores_table")]
    fn to_metric_scores_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_metric_scores_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyScorecardReport("ScorecardReport", module = "finstack_quant.statements_analytics._scorecards") |s| {
    status -> PyResult<String> = crate::bindings::extract::label(&s.inner.status);
    message -> &str = &s.inner.message;
    warnings -> Vec<String> = s.inner.warnings.clone();
    errors -> Vec<String> = s.inner.errors.clone();
});

serde_getters!(
    PyScorecardReport(
        "ScorecardReport",
        module = "finstack_quant.statements_analytics._scorecards"
    ) | s
        | {
            data = &s.inner.data;
        }
);

serde_repr!(PyScorecardReport, "ScorecardReport");

wire_methods!(
    PyScorecardReport,
    rust_scorecards::ScorecardReport,
    "ScorecardReport",
    module = "finstack_quant.statements_analytics._scorecards"
);

impl PyScorecardReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyScorecardReport,
    "ScorecardReport",
    module = "finstack_quant.statements_analytics._scorecards"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension")]
#[pyclass(
    name = "CreditScorecardExtension",
    module = "finstack_quant.statements_analytics",
    frozen,
    skip_from_py_object
)]
pub struct PyCreditScorecardExtension {
    pub(crate) inner: rust_scorecards::CreditScorecardExtension,
}

#[pymethods]
impl PyCreditScorecardExtension {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension.__repr__")]
    fn __repr__(&self) -> String {
        format!(
            "CreditScorecardExtension(rating_scale={:?})",
            self.inner.rating_scale().get_id()
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension.__init__")]
    #[new]
    #[pyo3(text_signature = "(config, registry)")]
    fn new(
        config: PyScorecardConfig,
        registry: PyRef<'_, PyRatingScaleRegistry>,
    ) -> PyResult<Self> {
        rust_scorecards::CreditScorecardExtension::new(config.inner, &registry.inner)
            .map(|inner| Self { inner })
            .map_err(crate::errors::statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension.rating_scale")]
    #[getter]
    fn rating_scale(&self) -> PyRatingScaleEntry {
        PyRatingScaleEntry {
            inner: self.inner.rating_scale().clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension.config")]
    #[getter]
    fn config(&self) -> PyScorecardConfig {
        PyScorecardConfig {
            inner: self.inner.config().clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension.execute")]
    fn execute(
        &self,
        model: PyRef<'_, PyFinancialModelSpec>,
        results: PyRef<'_, PyStatementResult>,
    ) -> PyResult<PyScorecardReport> {
        let model = &model.inner;
        let results = &results.inner;
        let inner = self
            .inner
            .execute(model, results)
            .map_err(crate::errors::statements_to_py)?;
        Ok(PyScorecardReport { inner })
    }
}

/// Register scorecard types and functions on the parent module.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyScorecardMetric>()?;
    m.add_class::<PyScorecardConfig>()?;
    m.add_class::<PyScorecardReport>()?;
    m.add_class::<PyCreditScorecardExtension>()?;
    Ok(())
}
