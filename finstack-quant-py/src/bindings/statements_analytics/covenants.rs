//! Covenant evaluation and breach forecasting over evaluated statement results.

use crate::bindings::core::money::PyMoney;
use crate::bindings::covenants::{PyCovenantEngine, PyCovenantForecastConfig, PyFutureBreach};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis::{
    CovenantBridgePoint, CovenantCushionBinding, CovenantCushionRow,
};
use pyo3::prelude::*;

#[pyclass(
    name = "StatementCovenantSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantSpec")]
#[derive(Clone)]
pub(crate) struct PyStatementCovenantSpec {
    pub(crate) inner: finstack_quant_statements_analytics::analysis::StatementCovenantSpec,
}

impl PyStatementCovenantSpec {
    pub(crate) fn from_inner(
        inner: finstack_quant_statements_analytics::analysis::StatementCovenantSpec,
    ) -> Self {
        Self { inner }
    }
}

serde_repr!(PyStatementCovenantSpec, "StatementCovenantSpec");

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
            crate::bindings::json_bridge::fields_from_py(py, fields, "StatementCovenantSpec")?;
        Ok(Self::from_inner(inner))
    }
}

py_getters!(PyStatementCovenantSpec("StatementCovenantSpec", module = "finstack_quant.statements_analytics._covenants") |s| {
    scope -> PyResult<String> = crate::bindings::extract::label(&s.inner.scope);
    covenant_ids -> Vec<String> = s.inner.covenant_ids.clone();
    periods -> Vec<String> = s.inner.periods.iter().map(ToString::to_string).collect();
});

py_py_getters!(PyStatementCovenantSpec("StatementCovenantSpec", module = "finstack_quant.statements_analytics._covenants") |s, py, 'py| {
    observed_through -> PyResult<Bound<'py, PyAny>> =
        crate::bindings::date_utils::date_to_py(py, s.inner.observed_through);
});

serde_getters!(
    PyStatementCovenantSpec(
        "StatementCovenantSpec",
        module = "finstack_quant.statements_analytics._covenants"
    ) | s
        | {
            bindings = &s.inner.bindings;
        }
);

wire_methods!(
    PyStatementCovenantSpec,
    finstack_quant_statements_analytics::analysis::StatementCovenantSpec,
    "StatementCovenantSpec",
    module = "finstack_quant.statements_analytics._covenants"
);

#[pyclass(
    name = "StatementCovenantAssessment",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "StatementCovenantAssessment")]
#[derive(Clone)]
pub(crate) struct PyStatementCovenantAssessment {
    pub(crate) inner: finstack_quant_statements_analytics::analysis::StatementCovenantAssessment,
}

impl PyStatementCovenantAssessment {
    pub(crate) fn from_inner(
        inner: finstack_quant_statements_analytics::analysis::StatementCovenantAssessment,
    ) -> Self {
        Self { inner }
    }
}

serde_repr!(PyStatementCovenantAssessment, "StatementCovenantAssessment");

py_getters!(PyStatementCovenantAssessment("StatementCovenantAssessment", module = "finstack_quant.statements_analytics._covenants") |s| {
    scope -> PyResult<String> = crate::bindings::extract::label(&s.inner.scope);
});

serde_getters!(
    PyStatementCovenantAssessment(
        "StatementCovenantAssessment",
        module = "finstack_quant.statements_analytics._covenants"
    ) | s
        | {
            provenance = &s.inner.provenance;
            periods = &s.inner.periods;
        }
);

tabular_methods!(
    PyStatementCovenantAssessment,
    "StatementCovenantAssessment",
    module = "finstack_quant.statements_analytics._covenants",
    table = to_table
);

plot_accessor!(
    PyStatementCovenantAssessment,
    "StatementCovenantAssessment",
    module = "finstack_quant.statements_analytics._covenants"
);

wire_methods!(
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
pub(crate) struct PyStatementCovenantForecast {
    pub(crate) inner: finstack_quant_statements_analytics::analysis::StatementCovenantForecast,
}

impl PyStatementCovenantForecast {
    pub(crate) fn from_inner(
        inner: finstack_quant_statements_analytics::analysis::StatementCovenantForecast,
    ) -> Self {
        Self { inner }
    }
}

serde_repr!(PyStatementCovenantForecast, "StatementCovenantForecast");
wire_methods!(
    PyStatementCovenantForecast,
    finstack_quant_statements_analytics::analysis::StatementCovenantForecast,
    "StatementCovenantForecast",
    module = "finstack_quant.statements_analytics._covenants"
);

py_getters!(PyStatementCovenantForecast("StatementCovenantForecast", module = "finstack_quant.statements_analytics._covenants") |s| {
    config -> PyCovenantForecastConfig =
        PyCovenantForecastConfig::from_inner(s.inner.config.clone());
    assessment -> PyStatementCovenantAssessment =
        PyStatementCovenantAssessment::from_inner(s.inner.assessment.clone());
    breaches -> Vec<PyFutureBreach> = s
        .inner
        .breaches
        .iter()
        .cloned()
        .map(PyFutureBreach::from_inner)
        .collect();
});

py_py_getters!(PyStatementCovenantForecast("StatementCovenantForecast", module = "finstack_quant.statements_analytics._covenants") |s, py, 'py| {
    reference_date -> PyResult<Option<Bound<'py, PyAny>>> =
        crate::bindings::date_utils::opt_date_to_py(py, s.inner.reference_date);
});

serde_getters!(
    PyStatementCovenantForecast(
        "StatementCovenantForecast",
        module = "finstack_quant.statements_analytics._covenants"
    ) | s
        | {
            sampling_meta = &s.inner.sampling_meta;
        }
);

tabular_methods!(
    PyStatementCovenantForecast,
    "StatementCovenantForecast",
    module = "finstack_quant.statements_analytics._covenants",
    table = to_table
);

#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "assess_statement_covenants")]
#[pyfunction]
fn assess_statement_covenants(
    py: Python<'_>,
    engine: &PyCovenantEngine,
    model: PyRef<'_, PyFinancialModelSpec>,
    results: PyRef<'_, PyStatementResult>,
    spec: &PyStatementCovenantSpec,
) -> PyResult<PyStatementCovenantAssessment> {
    let model = &model.inner;
    let results = &results.inner;
    let inner = py
        .detach(|| {
            finstack_quant_statements_analytics::analysis::assess_statement_covenants(
                &engine.inner,
                model,
                results,
                &spec.inner,
            )
        })
        .map_err(core_to_py)?;
    Ok(PyStatementCovenantAssessment::from_inner(inner))
}

#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "forecast_statement_covenants")]
#[pyfunction]
fn forecast_statement_covenants(
    py: Python<'_>,
    engine: &PyCovenantEngine,
    model: PyRef<'_, PyFinancialModelSpec>,
    results: PyRef<'_, PyStatementResult>,
    spec: &PyStatementCovenantSpec,
    config: &PyCovenantForecastConfig,
) -> PyResult<PyStatementCovenantForecast> {
    let model = &model.inner;
    let results = &results.inner;
    let inner = py
        .detach(|| {
            finstack_quant_statements_analytics::analysis::forecast_statement_covenants(
                &engine.inner,
                model,
                results,
                &spec.inner,
                config.inner.clone(),
            )
        })
        .map_err(core_to_py)?;
    Ok(PyStatementCovenantForecast::from_inner(inner))
}

#[pyclass(
    name = "CovenantCushionRow",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "CovenantCushionRow")]
#[derive(Clone)]
pub(crate) struct PyCovenantCushionRow {
    pub(crate) inner: CovenantCushionRow,
}

impl PyCovenantCushionRow {
    pub(crate) fn from_inner(inner: CovenantCushionRow) -> Self {
        Self { inner }
    }
}

serde_repr!(PyCovenantCushionRow, "CovenantCushionRow");
wire_methods!(
    PyCovenantCushionRow,
    CovenantCushionRow,
    "CovenantCushionRow",
    module = "finstack_quant.statements_analytics._covenants"
);

py_getters!(PyCovenantCushionRow("CovenantCushionRow", module = "finstack_quant.statements_analytics._covenants") |s| {
    period -> String = s.inner.period.to_string();
    covenant_id -> &str = &s.inner.covenant_id;
    passed -> Option<bool> = s.inner.passed;
    actual_value -> Option<f64> = s.inner.actual_value;
    threshold -> Option<f64> = s.inner.threshold;
    ebitda_cushion_fraction -> Option<f64> = s.inner.ebitda_cushion_fraction;
    denominator_cushion_amount -> Option<PyMoney> = s.inner.denominator_cushion_amount.map(PyMoney::from_inner);
    equity_cure_required -> Option<PyMoney> = s.inner.equity_cure_required.map(PyMoney::from_inner);
    debt_paydown_required -> Option<PyMoney> = s.inner.debt_paydown_required.map(PyMoney::from_inner);
});

py_py_getters!(PyCovenantCushionRow("CovenantCushionRow", module = "finstack_quant.statements_analytics._covenants") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> =
        crate::bindings::date_utils::date_to_py(py, s.inner.date);
});

#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "compute_covenant_cushions")]
#[pyfunction]
#[pyo3(signature = (assessment, results, bindings=None))]
fn compute_covenant_cushions(
    py: Python<'_>,
    assessment: &PyStatementCovenantAssessment,
    results: PyRef<'_, PyStatementResult>,
    bindings: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<PyCovenantCushionRow>> {
    let bindings: Vec<CovenantCushionBinding> = match bindings {
        Some(obj) => crate::bindings::json_bridge::py_to_serde(py, obj, "bindings")?,
        None => Vec::new(),
    };
    let assessment = &assessment.inner;
    let results = &results.inner;
    let rows = py
        .detach(|| {
            finstack_quant_statements_analytics::analysis::compute_covenant_cushions(
                assessment, results, &bindings,
            )
        })
        .map_err(core_to_py)?;
    Ok(rows
        .into_iter()
        .map(PyCovenantCushionRow::from_inner)
        .collect())
}

#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "covenant_cushions_table")]
#[pyfunction]
#[pyo3(text_signature = "(rows)")]
fn covenant_cushions_table(
    rows: Vec<PyRef<'_, PyCovenantCushionRow>>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let raw: Vec<CovenantCushionRow> = rows.iter().map(|row| row.inner.clone()).collect();
    let table = CovenantCushionRow::to_table(&raw).map_err(core_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

/// One side of a bridge: the assessment, its statement run and the period label.
type BridgeSide<'py> = (
    PyRef<'py, PyStatementCovenantAssessment>,
    PyRef<'py, PyStatementResult>,
    String,
);

fn bridge_point<'a>(side: &'a BridgeSide<'_>) -> PyResult<CovenantBridgePoint<'a>> {
    let (assessment, results, period) = side;
    Ok(CovenantBridgePoint {
        assessment: &assessment.inner,
        results: &results.inner,
        period: crate::bindings::statements::parse_period_id(period)?,
    })
}

#[doc = pydoc!("finstack_quant.statements_analytics._covenants", "covenant_bridge")]
#[pyfunction]
#[pyo3(text_signature = "(before, after, binding)")]
fn covenant_bridge<'py>(
    py: Python<'py>,
    before: BridgeSide<'py>,
    after: BridgeSide<'py>,
    binding: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let binding: CovenantCushionBinding =
        crate::bindings::json_bridge::py_to_serde(py, binding, "binding")?;
    let (before, after) = (bridge_point(&before)?, bridge_point(&after)?);
    let bridge = py
        .detach(|| {
            finstack_quant_statements_analytics::analysis::covenant_bridge(before, after, &binding)
        })
        .map_err(core_to_py)?;
    crate::bindings::json_bridge::serde_to_py(py, &bridge)
}

/// Register the statement covenant functions.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyStatementCovenantSpec>()?;
    m.add_class::<PyStatementCovenantAssessment>()?;
    m.add_class::<PyStatementCovenantForecast>()?;
    m.add_class::<PyCovenantCushionRow>()?;
    m.add_function(pyo3::wrap_pyfunction!(assess_statement_covenants, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(forecast_statement_covenants, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_covenant_cushions, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(covenant_cushions_table, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(covenant_bridge, m)?)?;
    Ok(())
}
