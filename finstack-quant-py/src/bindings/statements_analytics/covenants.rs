//! Covenant evaluation and breach forecasting over evaluated statement results.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::covenants::{PyCovenantEngine, PyCovenantForecastConfig, PyFutureBreach};
use crate::bindings::macros::tabular_methods;
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::core_to_py;
use pyo3::prelude::*;

#[pyclass(
    name = "StatementCovenantSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec")]
#[derive(Clone)]
struct PyStatementCovenantSpec {
    inner: finstack_quant_statements_analytics::analysis::StatementCovenantSpec,
}

crate::bindings::macros::serde_repr!(PyStatementCovenantSpec, "StatementCovenantSpec");

crate::bindings::macros::py_getters!(PyStatementCovenantSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec.scope")]
    scope -> PyResult<String> = crate::bindings::extract::label(&s.inner.scope);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec.covenant_ids")]
    covenant_ids -> Vec<String> = s.inner.covenant_ids.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec.periods")]
    periods -> Vec<String> = s.inner.periods.iter().map(ToString::to_string).collect();
});

#[pymethods]
impl PyStatementCovenantSpec {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec.observed_through")]
    fn observed_through<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.observed_through)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec.bindings")]
    fn bindings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.bindings)
    }
}
crate::bindings::macros::wire_methods!(
    PyStatementCovenantSpec,
    finstack_quant_statements_analytics::analysis::StatementCovenantSpec,
    "StatementCovenantSpec",
    module = "finstack_quant.statements_analytics._covenants"
);

#[pymethods]
impl PyStatementCovenantSpec {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, scope, covenant_ids, periods, observed_through, bindings)"
    )]
    #[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner =
            crate::bindings::module_utils::fields_from_py(py, fields, "StatementCovenantSpec")?;
        Ok(Self { inner })
    }
}

#[pyclass(
    name = "StatementCovenantAssessment",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantAssessment")]
#[derive(Clone)]
struct PyStatementCovenantAssessment {
    inner: finstack_quant_statements_analytics::analysis::StatementCovenantAssessment,
}

crate::bindings::macros::serde_repr!(PyStatementCovenantAssessment, "StatementCovenantAssessment");

#[pymethods]
impl PyStatementCovenantAssessment {
    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantAssessment.provenance")]
    fn provenance<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.provenance)
    }
}

impl PyStatementCovenantAssessment {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyStatementCovenantAssessment,
    "StatementCovenantAssessment",
    module = "finstack_quant.statements_analytics._covenants"
);

crate::bindings::macros::wire_methods!(
    PyStatementCovenantAssessment,
    finstack_quant_statements_analytics::analysis::StatementCovenantAssessment,
    "StatementCovenantAssessment",
    module = "finstack_quant.statements_analytics._covenants"
);

#[pyclass(
    name = "StatementCovenantForecast",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantForecast")]
#[derive(Clone)]
struct PyStatementCovenantForecast {
    inner: finstack_quant_statements_analytics::analysis::StatementCovenantForecast,
}

crate::bindings::macros::serde_repr!(PyStatementCovenantForecast, "StatementCovenantForecast");
crate::bindings::macros::wire_methods!(
    PyStatementCovenantForecast,
    finstack_quant_statements_analytics::analysis::StatementCovenantForecast,
    "StatementCovenantForecast",
    module = "finstack_quant.statements_analytics._covenants"
);

#[pymethods]
impl PyStatementCovenantForecast {
    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantForecast.assessment")]
    fn assessment(&self) -> PyStatementCovenantAssessment {
        PyStatementCovenantAssessment {
            inner: self.inner.assessment.clone(),
        }
    }

    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantForecast.breaches")]
    fn breaches(&self) -> Vec<PyFutureBreach> {
        self.inner
            .breaches
            .iter()
            .cloned()
            .map(PyFutureBreach::from_inner)
            .collect()
    }

    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantForecast.reference_date")]
    fn reference_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.reference_date)
    }
}

impl PyStatementCovenantForecast {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyStatementCovenantForecast,
    "StatementCovenantForecast",
    module = "finstack_quant.statements_analytics._covenants"
);

#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "assess_statement_covenants")]
#[pyfunction]
fn assess_statement_covenants(
    engine: &PyCovenantEngine,
    model: PyRef<'_, PyFinancialModelSpec>,
    results: PyRef<'_, PyStatementResult>,
    spec: &PyStatementCovenantSpec,
) -> PyResult<PyStatementCovenantAssessment> {
    let model = &model.inner;
    let results = &results.inner;
    let inner = finstack_quant_statements_analytics::analysis::assess_statement_covenants(
        &engine.inner,
        model,
        results,
        &spec.inner,
    )
    .map_err(core_to_py)?;
    Ok(PyStatementCovenantAssessment { inner })
}

#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "forecast_statement_covenants")]
#[pyfunction]
fn forecast_statement_covenants(
    engine: &PyCovenantEngine,
    model: PyRef<'_, PyFinancialModelSpec>,
    results: PyRef<'_, PyStatementResult>,
    spec: &PyStatementCovenantSpec,
    config: &PyCovenantForecastConfig,
) -> PyResult<PyStatementCovenantForecast> {
    let model = &model.inner;
    let results = &results.inner;
    let inner = finstack_quant_statements_analytics::analysis::forecast_statement_covenants(
        &engine.inner,
        model,
        results,
        &spec.inner,
        config.inner.clone(),
    )
    .map_err(core_to_py)?;
    Ok(PyStatementCovenantForecast { inner })
}

/// Register the statement covenant functions.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyStatementCovenantSpec>()?;
    m.add_class::<PyStatementCovenantAssessment>()?;
    m.add_class::<PyStatementCovenantForecast>()?;
    m.add_function(pyo3::wrap_pyfunction!(assess_statement_covenants, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(forecast_statement_covenants, m)?)?;
    Ok(())
}
