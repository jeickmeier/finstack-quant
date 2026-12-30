//! Python bindings for internal credit scorecards
//! ([`finstack_quant_statements_analytics::extensions`]). Templates, analyst scores
//! and adjustments are plain data checked against their Rust types.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::extract::label;
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::extensions as rust_scorecards;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardConfig")]
#[pyclass(
    name = "ScorecardConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyScorecardConfig {
    pub(crate) inner: rust_scorecards::ScorecardConfig,
}

#[pymethods]
impl PyScorecardConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardConfig.__init__")]
    #[new]
    #[pyo3(signature = (template, period, analyst_scores=None, adjustments=None, min_rating=None))]
    fn new(
        py: Python<'_>,
        template: &Bound<'_, PyAny>,
        period: &str,
        analyst_scores: Option<&Bound<'_, PyAny>>,
        adjustments: Option<&Bound<'_, PyAny>>,
        min_rating: Option<String>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: rust_scorecards::ScorecardConfig {
                template: py_to_serde(py, template, "template")?,
                period: period.parse().map_err(core_to_py)?,
                analyst_scores: analyst_scores
                    .map(|value| py_to_serde(py, value, "analyst_scores"))
                    .transpose()?
                    .unwrap_or_default(),
                adjustments: adjustments
                    .map(|value| py_to_serde(py, value, "adjustments"))
                    .transpose()?
                    .unwrap_or_default(),
                min_rating,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardConfig.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner
            .validate()
            .map_err(crate::errors::statements_to_py)
    }
}

py_getters!(PyScorecardConfig("ScorecardConfig", module = "finstack_quant.statements_analytics._scorecards") |s| {
    period -> String = s.inner.period.to_string();
    min_rating -> Option<&str> = s.inner.min_rating.as_deref();
});

serde_getters!(
    PyScorecardConfig(
        "ScorecardConfig",
        module = "finstack_quant.statements_analytics._scorecards"
    ) | s
        | {
            template = &s.inner.template;
            analyst_scores = &s.inner.analyst_scores;
            adjustments = &s.inner.adjustments;
        }
);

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
    frozen
)]
#[derive(Clone)]
pub struct PyScorecardReport {
    pub(crate) inner: rust_scorecards::ScorecardReport,
}

#[pymethods]
impl PyScorecardReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardReport.to_groups_table")]
    fn to_groups_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_groups_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "ScorecardReport.to_factors_table")]
    fn to_factors_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_factors_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyScorecardReport("ScorecardReport", module = "finstack_quant.statements_analytics._scorecards") |s| {
    status -> PyResult<String> = label(&s.inner.status);
    message -> &str = &s.inner.message;
    template -> &str = &s.inner.template;
    source -> &str = &s.inner.source;
    edition -> &str = &s.inner.edition;
    period -> String = s.inner.period.to_string();
    forecast -> bool = s.inner.forecast;
    rating_scale -> &str = &s.inner.rating_scale;
    rating_scale_source -> &str = &s.inner.rating_scale_source;
    total_score -> Option<f64> = s.inner.total_score;
    anchor_rating -> Option<&str> = s.inner.anchor_rating.as_deref();
    notches -> Option<i32> = s.inner.notches;
    rating -> Option<&str> = s.inner.rating.as_deref();
    coverage -> f64 = s.inner.coverage;
    min_rating -> Option<&str> = s.inner.min_rating.as_deref();
    minimum_check -> PyResult<Option<String>> = s.inner.minimum_check.as_ref().map(label).transpose();
});

py_py_getters!(PyScorecardReport("ScorecardReport", module = "finstack_quant.statements_analytics._scorecards") |s, py, 'py| {
    edition_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.edition_date);
});

serde_getters!(
    PyScorecardReport(
        "ScorecardReport",
        module = "finstack_quant.statements_analytics._scorecards"
    ) | s
        | {
            groups = &s.inner.groups;
            factors = &s.inner.factors;
            adjustments = &s.inner.adjustments;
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
        let table = self.inner.to_table().map_err(core_to_py)?;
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
    frozen
)]
pub struct PyCreditScorecardExtension {
    pub(crate) inner: rust_scorecards::CreditScorecardExtension,
}

#[pymethods]
impl PyCreditScorecardExtension {
    fn __repr__(&self) -> String {
        format!(
            "CreditScorecardExtension(template={:?})",
            self.inner.config().template.name
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension.__init__")]
    #[new]
    #[pyo3(text_signature = "(config)")]
    fn new(config: PyScorecardConfig) -> PyResult<Self> {
        rust_scorecards::CreditScorecardExtension::new(config.inner)
            .map(|inner| Self { inner })
            .map_err(crate::errors::statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "CreditScorecardExtension.execute")]
    fn execute(
        &self,
        py: Python<'_>,
        model: PyRef<'_, PyFinancialModelSpec>,
        results: PyRef<'_, PyStatementResult>,
    ) -> PyResult<PyScorecardReport> {
        let model = &model.inner;
        let results = &results.inner;
        let inner = py
            .detach(|| self.inner.execute(model, results))
            .map_err(crate::errors::statements_to_py)?;
        Ok(PyScorecardReport { inner })
    }
}

py_getters!(PyCreditScorecardExtension("CreditScorecardExtension", module = "finstack_quant.statements_analytics._scorecards") |s| {
    config -> PyScorecardConfig = PyScorecardConfig {
        inner: s.inner.config().clone(),
    };
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._scorecards", "internal_scorecard_template")]
#[pyfunction]
#[pyo3(text_signature = "()")]
fn internal_scorecard_template(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let template =
        rust_scorecards::internal_scorecard_template().map_err(crate::errors::statements_to_py)?;
    serde_to_py(py, &template)
}

/// Register scorecard types and functions on the parent module.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyScorecardConfig>()?;
    m.add_class::<PyScorecardReport>()?;
    m.add_class::<PyCreditScorecardExtension>()?;
    m.add_function(wrap_pyfunction!(internal_scorecard_template, m)?)?;
    Ok(())
}
