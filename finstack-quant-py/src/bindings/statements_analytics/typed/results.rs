//! Sensitivity, variance, scenario, and bridge result Python bindings.

use super::config::PySensitivityConfig;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::parse_period_id;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{
    BridgeChart as RustBridgeChart, BridgeStep as RustBridgeStep, ScenarioDiff as RustScenarioDiff,
    ScenarioResults, SensitivityResult as RustSensitivityResult, TornadoEntry as RustTornadoEntry,
    VarianceReport as RustVarianceReport, VarianceRow as RustVarianceRow,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "TornadoEntry")]
#[pyclass(
    name = "TornadoEntry",
    module = "finstack_quant.statements_analytics",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyTornadoEntry {
    pub(crate) inner: RustTornadoEntry,
}

impl PyTornadoEntry {
    pub(crate) fn from_inner(inner: RustTornadoEntry) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyTornadoEntry {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "TornadoEntry.parameter_id")]
    #[getter]
    fn parameter_id(&self) -> &str {
        &self.inner.parameter_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "TornadoEntry.downside")]
    #[getter]
    fn downside(&self) -> f64 {
        self.inner.downside
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "TornadoEntry.upside")]
    #[getter]
    fn upside(&self) -> f64 {
        self.inner.upside
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "TornadoEntry.swing")]
    #[getter]
    fn swing(&self) -> f64 {
        self.inner.swing()
    }

    fn __repr__(&self) -> String {
        format!(
            "TornadoEntry(parameter_id='{}', downside={}, upside={})",
            self.inner.parameter_id, self.inner.downside, self.inner.upside
        )
    }
}

wire_methods!(
    PyTornadoEntry,
    RustTornadoEntry,
    "TornadoEntry",
    module = "finstack_quant.statements_analytics._typed.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult")]
#[pyclass(
    name = "SensitivityResult",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PySensitivityResult {
    pub(crate) inner: RustSensitivityResult,
}

crate::bindings::macros::serde_repr!(PySensitivityResult, "SensitivityResult", field_order);

#[pymethods]
impl PySensitivityResult {
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.target_metrics")]
    #[getter]
    fn target_metrics(&self) -> Vec<String> {
        self.inner.config.target_metrics.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.config")]
    #[getter]
    fn config(&self) -> PySensitivityConfig {
        PySensitivityConfig {
            inner: self.inner.config.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.baseline")]
    #[getter]
    fn baseline(&self) -> Option<PyStatementResult> {
        self.inner
            .baseline
            .clone()
            .map(|inner| PyStatementResult { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.scenarios")]
    #[getter]
    fn scenarios(&self) -> Vec<(std::collections::BTreeMap<String, f64>, PyStatementResult)> {
        self.inner
            .scenarios
            .iter()
            .map(|scenario| {
                (
                    scenario
                        .parameter_values
                        .iter()
                        .map(|(k, v)| (k.clone(), *v))
                        .collect(),
                    PyStatementResult {
                        inner: scenario.results.clone(),
                    },
                )
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.to_arrow")]
    #[pyo3(signature = (metrics=None))]
    fn to_arrow(&self, metrics: Option<Vec<String>>) -> PyResult<PyArrowTable> {
        self.to_arrow_table(metrics)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.to_pandas")]
    #[pyo3(signature = (metrics=None))]
    fn to_pandas<'py>(
        &self,
        py: Python<'py>,
        metrics: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.to_arrow_table(metrics)?)?;
        PyArrowTable::to_pandas(&table, py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.to_polars")]
    #[pyo3(signature = (metrics=None))]
    fn to_polars<'py>(
        &self,
        py: Python<'py>,
        metrics: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.to_arrow_table(metrics)?)?;
        PyArrowTable::to_polars(&table, py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.to_pyarrow")]
    #[pyo3(signature = (metrics=None))]
    fn to_pyarrow<'py>(
        &self,
        py: Python<'py>,
        metrics: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.to_arrow_table(metrics)?)?;
        PyArrowTable::to_pyarrow(&table, py)
    }

    #[pyo3(signature = (requested_schema = None))]
    fn __arrow_c_stream__<'py>(
        &self,
        py: Python<'py>,
        requested_schema: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyCapsule>> {
        let _ = requested_schema;
        self.to_arrow_table(None)?.arrow_c_stream(py)
    }

    fn __arrow_c_schema__<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Bound<'py, pyo3::types::PyCapsule>> {
        self.to_arrow_table(None)?.arrow_c_schema(py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.get_parameter_value")]
    fn get_parameter_value(&self, scenario_index: usize, parameter: &str) -> PyResult<Option<f64>> {
        self.inner
            .get_parameter_value(scenario_index, parameter)
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "SensitivityResult.get_value")]
    fn get_value(
        &self,
        scenario_index: usize,
        node_id: &str,
        period: &str,
    ) -> PyResult<Option<f64>> {
        self.inner
            .get_value(scenario_index, node_id, &parse_period_id(period)?)
            .map_err(statements_to_py)
    }

    fn _repr_html_(&self) -> Option<String> {
        self.to_arrow_table(None).ok().map(|t| t.render_html())
    }
}

impl PySensitivityResult {
    fn to_arrow_table(&self, metrics: Option<Vec<String>>) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_table(metrics.as_deref())
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

wire_methods!(
    PySensitivityResult,
    RustSensitivityResult,
    "SensitivityResult",
    module = "finstack_quant.statements_analytics._typed.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceRow")]
#[pyclass(
    name = "VarianceRow",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyVarianceRow {
    inner: RustVarianceRow,
}

crate::bindings::macros::serde_repr!(PyVarianceRow, "VarianceRow");
crate::bindings::macros::wire_methods!(
    PyVarianceRow,
    RustVarianceRow,
    "VarianceRow",
    module = "finstack_quant.statements_analytics._typed.results"
);

#[pymethods]
impl PyVarianceRow {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceRow.period")]
    #[getter]
    fn period(&self) -> String {
        self.inner.period.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceRow.metric")]
    #[getter]
    fn metric(&self) -> &str {
        &self.inner.metric
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceRow.baseline")]
    #[getter]
    fn baseline(&self) -> f64 {
        self.inner.baseline
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceRow.comparison")]
    #[getter]
    fn comparison(&self) -> f64 {
        self.inner.comparison
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceRow.abs_var")]
    #[getter]
    fn abs_var(&self) -> f64 {
        self.inner.abs_var
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceRow.pct_var")]
    #[getter]
    fn pct_var(&self) -> Option<f64> {
        self.inner.pct_var
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceReport")]
#[pyclass(
    name = "VarianceReport",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyVarianceReport {
    pub(crate) inner: RustVarianceReport,
}

crate::bindings::macros::serde_repr!(PyVarianceReport, "VarianceReport", field_order);

#[pymethods]
impl PyVarianceReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceReport.baseline_label")]
    #[getter]
    fn baseline_label(&self) -> &str {
        &self.inner.baseline_label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceReport.comparison_label")]
    #[getter]
    fn comparison_label(&self) -> &str {
        &self.inner.comparison_label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "VarianceReport.rows")]
    #[getter]
    fn rows(&self) -> Vec<PyVarianceRow> {
        self.inner
            .rows
            .iter()
            .cloned()
            .map(|inner| PyVarianceRow { inner })
            .collect()
    }
}

wire_methods!(
    PyVarianceReport,
    RustVarianceReport,
    "VarianceReport",
    module = "finstack_quant.statements_analytics._typed.results"
);

impl PyVarianceReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyVarianceReport,
    "VarianceReport",
    module = "finstack_quant.statements_analytics._typed.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioResults")]
#[pyclass(
    name = "ScenarioResults",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyScenarioResults {
    pub(crate) inner: ScenarioResults,
}

#[pymethods]
impl PyScenarioResults {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioResults.names")]
    #[getter]
    fn names(&self) -> Vec<String> {
        self.inner.names()
    }

    fn __repr__(&self) -> String {
        format!("ScenarioResults(scenarios={})", self.inner.scenarios.len())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioResults.get")]
    fn get(&self, name: &str) -> Option<PyStatementResult> {
        self.inner
            .get(name)
            .cloned()
            .map(|inner| PyStatementResult { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioResults.to_arrow")]
    #[pyo3(text_signature = "($self, metrics)")]
    fn to_arrow(&self, metrics: Vec<String>) -> PyResult<PyArrowTable> {
        let refs: Vec<&str> = metrics.iter().map(String::as_str).collect();
        let table = self
            .inner
            .to_comparison_table(&refs)
            .map_err(crate::errors::statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioResults.to_pandas")]
    fn to_pandas<'py>(&self, py: Python<'py>, metrics: Vec<String>) -> PyResult<Bound<'py, PyAny>> {
        let arrow = Bound::new(py, self.to_arrow(metrics)?)?;
        PyArrowTable::to_pandas(&arrow, py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioResults.to_polars")]
    fn to_polars<'py>(&self, py: Python<'py>, metrics: Vec<String>) -> PyResult<Bound<'py, PyAny>> {
        let arrow = Bound::new(py, self.to_arrow(metrics)?)?;
        PyArrowTable::to_polars(&arrow, py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioResults.to_pyarrow")]
    fn to_pyarrow<'py>(
        &self,
        py: Python<'py>,
        metrics: Vec<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let arrow = Bound::new(py, self.to_arrow(metrics)?)?;
        PyArrowTable::to_pyarrow(&arrow, py)
    }
}

wire_methods!(
    PyScenarioResults,
    ScenarioResults,
    "ScenarioResults",
    module = "finstack_quant.statements_analytics._typed.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioDiff")]
#[pyclass(
    name = "ScenarioDiff",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyScenarioDiff {
    pub(crate) inner: RustScenarioDiff,
}

crate::bindings::macros::serde_repr!(PyScenarioDiff, "ScenarioDiff", field_order);

#[pymethods]
impl PyScenarioDiff {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioDiff.baseline")]
    #[getter]
    fn baseline(&self) -> &str {
        &self.inner.baseline
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioDiff.comparison")]
    #[getter]
    fn comparison(&self) -> &str {
        &self.inner.comparison
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "ScenarioDiff.variance")]
    #[getter]
    fn variance(&self) -> PyVarianceReport {
        PyVarianceReport {
            inner: self.inner.variance.clone(),
        }
    }
}

wire_methods!(
    PyScenarioDiff,
    RustScenarioDiff,
    "ScenarioDiff",
    module = "finstack_quant.statements_analytics._typed.results"
);

impl PyScenarioDiff {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .variance
            .to_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyScenarioDiff,
    "ScenarioDiff",
    module = "finstack_quant.statements_analytics._typed.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeStep")]
#[pyclass(
    name = "BridgeStep",
    module = "finstack_quant.statements_analytics",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyBridgeStep {
    pub(crate) inner: RustBridgeStep,
}

crate::bindings::macros::serde_repr!(PyBridgeStep, "BridgeStep");
crate::bindings::macros::wire_methods!(
    PyBridgeStep,
    RustBridgeStep,
    "BridgeStep",
    module = "finstack_quant.statements_analytics._typed.results"
);

#[pymethods]
impl PyBridgeStep {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeStep.driver")]
    #[getter]
    fn driver(&self) -> &str {
        &self.inner.driver
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeStep.contribution")]
    #[getter]
    fn contribution(&self) -> f64 {
        self.inner.contribution
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart")]
#[pyclass(
    name = "BridgeChart",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyBridgeChart {
    pub(crate) inner: RustBridgeChart,
}

crate::bindings::macros::serde_repr!(PyBridgeChart, "BridgeChart", field_order);

#[pymethods]
impl PyBridgeChart {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.target_metric")]
    #[getter]
    fn target_metric(&self) -> &str {
        &self.inner.target_metric
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.period")]
    #[getter]
    fn period(&self) -> String {
        self.inner.period.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.baseline_label")]
    #[getter]
    fn baseline_label(&self) -> &str {
        &self.inner.baseline_label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.comparison_label")]
    #[getter]
    fn comparison_label(&self) -> &str {
        &self.inner.comparison_label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.baseline_value")]
    #[getter]
    fn baseline_value(&self) -> f64 {
        self.inner.baseline_value
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.comparison_value")]
    #[getter]
    fn comparison_value(&self) -> f64 {
        self.inner.comparison_value
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.steps")]
    #[getter]
    fn steps(&self) -> Vec<PyBridgeStep> {
        self.inner
            .steps
            .iter()
            .map(|step| PyBridgeStep {
                inner: step.clone(),
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.results", "BridgeChart.unexplained")]
    #[getter]
    fn unexplained(&self) -> f64 {
        self.inner.unexplained
    }
}

wire_methods!(
    PyBridgeChart,
    RustBridgeChart,
    "BridgeChart",
    module = "finstack_quant.statements_analytics._typed.results"
);

impl PyBridgeChart {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyBridgeChart,
    "BridgeChart",
    module = "finstack_quant.statements_analytics._typed.results"
);
