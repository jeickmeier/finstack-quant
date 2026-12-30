//! Sensitivity, variance, scenario, and bridge result Python bindings.

use super::config::PySensitivityConfig;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::parse_period_id;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{
    BridgeChart as RustBridgeChart, BridgeStep as RustBridgeStep, ScenarioDiff as RustScenarioDiff,
    ScenarioResults, SensitivityResult as RustSensitivityResult, TornadoEntry as RustTornadoEntry,
    VarianceReport as RustVarianceReport, VarianceRow as RustVarianceRow,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "TornadoEntry")]
#[pyclass(
    name = "TornadoEntry",
    module = "finstack_quant.statements_analytics",
    frozen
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

py_getters!(PyTornadoEntry("TornadoEntry", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    parameter_id -> &str = &s.inner.parameter_id;
    downside -> f64 = s.inner.downside;
    upside -> f64 = s.inner.upside;
    swing -> f64 = s.inner.swing();
});

serde_repr!(PyTornadoEntry, "TornadoEntry");

wire_methods!(
    PyTornadoEntry,
    RustTornadoEntry,
    "TornadoEntry",
    module = "finstack_quant.statements_analytics._analysis.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "SensitivityResult")]
#[pyclass(
    name = "SensitivityResult",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PySensitivityResult {
    pub(crate) inner: RustSensitivityResult,
}

serde_repr!(PySensitivityResult, "SensitivityResult", field_order);

plot_accessor!(
    PySensitivityResult,
    "SensitivityResult",
    module = "finstack_quant.statements_analytics._analysis.results"
);

#[pymethods]
impl PySensitivityResult {
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "SensitivityResult.get_parameter_value")]
    fn get_parameter_value(&self, scenario_index: usize, parameter: &str) -> PyResult<Option<f64>> {
        self.inner
            .get_parameter_value(scenario_index, parameter)
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "SensitivityResult.get_value")]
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
}

py_getters!(PySensitivityResult("SensitivityResult", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    target_metrics -> Vec<String> = s.inner.config.target_metrics.clone();
    config -> PySensitivityConfig = PySensitivityConfig {
        inner: s.inner.config.clone(),
    };
    baseline -> Option<PyStatementResult> = s
        .inner
        .baseline
        .clone()
        .map(|inner| PyStatementResult { inner });
    scenarios -> Vec<(std::collections::BTreeMap<String, f64>, PyStatementResult)> = s
        .inner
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
        .collect();
});

tabular_methods!(
    PySensitivityResult,
    "SensitivityResult",
    module = "finstack_quant.statements_analytics._analysis.results",
    builder = to_arrow_table,
    arg = (metrics: Option<Vec<String>> = None)
);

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
    module = "finstack_quant.statements_analytics._analysis.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "VarianceRow")]
#[pyclass(
    name = "VarianceRow",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyVarianceRow {
    inner: RustVarianceRow,
}

serde_repr!(PyVarianceRow, "VarianceRow");
wire_methods!(
    PyVarianceRow,
    RustVarianceRow,
    "VarianceRow",
    module = "finstack_quant.statements_analytics._analysis.results"
);

py_getters!(PyVarianceRow("VarianceRow", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    period -> String = s.inner.period.to_string();
    metric -> &str = &s.inner.metric;
    baseline -> f64 = s.inner.baseline;
    comparison -> f64 = s.inner.comparison;
    abs_var -> f64 = s.inner.abs_var;
    variance_fraction -> Option<f64> = s.inner.variance_fraction;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "VarianceReport")]
#[pyclass(
    name = "VarianceReport",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyVarianceReport {
    pub(crate) inner: RustVarianceReport,
}

serde_repr!(PyVarianceReport, "VarianceReport", field_order);

py_getters!(PyVarianceReport("VarianceReport", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    baseline_label -> &str = &s.inner.baseline_label;
    comparison_label -> &str = &s.inner.comparison_label;
    rows -> Vec<PyVarianceRow> = s
        .inner
        .rows
        .iter()
        .cloned()
        .map(|inner| PyVarianceRow { inner })
        .collect();
});

plot_accessor!(
    PyVarianceReport,
    "VarianceReport",
    module = "finstack_quant.statements_analytics._analysis.results"
);

wire_methods!(
    PyVarianceReport,
    RustVarianceReport,
    "VarianceReport",
    module = "finstack_quant.statements_analytics._analysis.results"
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
    module = "finstack_quant.statements_analytics._analysis.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "ScenarioResults")]
#[pyclass(
    name = "ScenarioResults",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyScenarioResults {
    pub(crate) inner: ScenarioResults,
}

#[pymethods]
impl PyScenarioResults {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "ScenarioResults.get")]
    fn get(&self, name: &str) -> Option<PyStatementResult> {
        self.inner
            .get(name)
            .cloned()
            .map(|inner| PyStatementResult { inner })
    }
}

py_getters!(PyScenarioResults("ScenarioResults", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    names -> Vec<String> = s.inner.names();
});

serde_repr!(PyScenarioResults, "ScenarioResults");

impl PyScenarioResults {
    fn to_arrow_table(&self, metrics: Vec<String>) -> PyResult<PyArrowTable> {
        let refs: Vec<&str> = metrics.iter().map(String::as_str).collect();
        let table = self
            .inner
            .to_comparison_table(&refs)
            .map_err(crate::errors::statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyScenarioResults,
    "ScenarioResults",
    module = "finstack_quant.statements_analytics._analysis.results",
    builder = to_arrow_table,
    required_arg = (metrics: Vec<String>)
);

wire_methods!(
    PyScenarioResults,
    ScenarioResults,
    "ScenarioResults",
    module = "finstack_quant.statements_analytics._analysis.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "ScenarioDiff")]
#[pyclass(
    name = "ScenarioDiff",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyScenarioDiff {
    pub(crate) inner: RustScenarioDiff,
}

serde_repr!(PyScenarioDiff, "ScenarioDiff", field_order);

py_getters!(PyScenarioDiff("ScenarioDiff", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    baseline -> &str = &s.inner.baseline;
    comparison -> &str = &s.inner.comparison;
    variance -> PyVarianceReport = PyVarianceReport {
        inner: s.inner.variance.clone(),
    };
});

wire_methods!(
    PyScenarioDiff,
    RustScenarioDiff,
    "ScenarioDiff",
    module = "finstack_quant.statements_analytics._analysis.results"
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
    module = "finstack_quant.statements_analytics._analysis.results"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "BridgeStep")]
#[pyclass(
    name = "BridgeStep",
    module = "finstack_quant.statements_analytics",
    frozen
)]
#[derive(Clone)]
pub struct PyBridgeStep {
    pub(crate) inner: RustBridgeStep,
}

serde_repr!(PyBridgeStep, "BridgeStep");
wire_methods!(
    PyBridgeStep,
    RustBridgeStep,
    "BridgeStep",
    module = "finstack_quant.statements_analytics._analysis.results"
);

py_getters!(PyBridgeStep("BridgeStep", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    driver -> &str = &s.inner.driver;
    contribution -> f64 = s.inner.contribution;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.results", "BridgeChart")]
#[pyclass(
    name = "BridgeChart",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyBridgeChart {
    pub(crate) inner: RustBridgeChart,
}

serde_repr!(PyBridgeChart, "BridgeChart", field_order);

py_getters!(PyBridgeChart("BridgeChart", module = "finstack_quant.statements_analytics._analysis.results") |s| {
    target_metric -> &str = &s.inner.target_metric;
    period -> String = s.inner.period.to_string();
    baseline_label -> &str = &s.inner.baseline_label;
    comparison_label -> &str = &s.inner.comparison_label;
    baseline_value -> f64 = s.inner.baseline_value;
    comparison_value -> f64 = s.inner.comparison_value;
    steps -> Vec<PyBridgeStep> = s
        .inner
        .steps
        .iter()
        .map(|step| PyBridgeStep {
            inner: step.clone(),
        })
        .collect();
    unexplained -> f64 = s.inner.unexplained;
});

plot_accessor!(
    PyBridgeChart,
    "BridgeChart",
    module = "finstack_quant.statements_analytics._analysis.results"
);

wire_methods!(
    PyBridgeChart,
    RustBridgeChart,
    "BridgeChart",
    module = "finstack_quant.statements_analytics._analysis.results"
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
    module = "finstack_quant.statements_analytics._analysis.results"
);
