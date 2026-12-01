//! Python wrappers for the statement evaluator and results.

use super::capital_structure::PyCapitalStructureCashflows;
use super::monte_carlo::{PyMonteCarloConfig, PyMonteCarloResults};
use super::parse_period_id;
use crate::bindings::core::dates::periods::PyPeriod;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::dataframe_utils::is_bool_scalar;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::wire_methods;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::{statements_to_py, type_error};
use finstack_quant_statements::evaluator::{ObservationCutoff, PeriodDateConvention};
use pyo3::prelude::*;
use pyo3::types::PyDict;

pub(crate) fn extract_observation_cutoff(value: &Bound<'_, PyAny>) -> PyResult<ObservationCutoff> {
    if value
        .extract::<&str>()
        .is_ok_and(|mode| mode == "full_snapshot")
    {
        Ok(ObservationCutoff::FullSnapshot)
    } else {
        py_to_date(value).map(ObservationCutoff::Through)
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult")]
#[pyclass(
    name = "StatementResult",
    module = "finstack_quant.statements",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyStatementResult {
    pub(crate) inner: finstack_quant_statements::evaluator::StatementResult,
}

wire_methods!(
    PyStatementResult,
    finstack_quant_statements::evaluator::StatementResult,
    "StatementResult",
    module = "finstack_quant.statements._evaluator"
);

#[pymethods]
impl PyStatementResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.get")]
    #[pyo3(text_signature = "($self, node_id, period)")]
    fn get(&self, node_id: &str, period: &str) -> PyResult<Option<f64>> {
        let pid = parse_period_id(period)?;
        Ok(self.inner.get(node_id, &pid))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.get_money")]
    #[pyo3(text_signature = "($self, node_id, period)")]
    fn get_money(&self, node_id: &str, period: &str) -> PyResult<Option<PyMoney>> {
        let pid = parse_period_id(period)?;
        Ok(self
            .inner
            .get_money(node_id, &pid)
            .map(|inner| PyMoney { inner }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.get_scalar")]
    #[pyo3(text_signature = "($self, node_id, period)")]
    fn get_scalar(&self, node_id: &str, period: &str) -> PyResult<Option<f64>> {
        let pid = parse_period_id(period)?;
        Ok(self.inner.get_scalar(node_id, &pid))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.get_or")]
    #[pyo3(text_signature = "($self, node_id, period, default)")]
    fn get_or(&self, node_id: &str, period: &str, default: &Bound<'_, PyAny>) -> PyResult<f64> {
        if is_bool_scalar(default) {
            return Err(type_error("default must be numeric, not bool"));
        }
        let default = default.extract::<f64>()?;
        let pid = parse_period_id(period)?;
        self.inner
            .get_or(node_id, &pid, default)
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.periods")]
    #[getter]
    fn periods(&self) -> Vec<PyPeriod> {
        self.inner
            .get_periods()
            .iter()
            .cloned()
            .map(PyPeriod::from_inner)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.all_periods")]
    #[pyo3(text_signature = "($self, node_id)")]
    fn all_periods(&self, node_id: &str) -> Vec<(String, f64)> {
        self.inner
            .all_periods(node_id)
            .map(|(pid, value)| (pid.to_string(), value))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.rollup")]
    #[pyo3(text_signature = "($self, model, spec)")]
    fn rollup(
        &self,
        py: Python<'_>,
        model: PyRef<'_, PyFinancialModelSpec>,
        spec: PyRef<'_, super::rollup::PyRollupSpec>,
    ) -> PyResult<Self> {
        let model = &model.inner;
        let spec = spec.inner.clone();
        let model_inner: &finstack_quant_statements::types::FinancialModelSpec = model;
        let result = &self.inner;
        let inner = py
            .detach(|| result.rollup(model_inner, &spec))
            .map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.cells")]
    #[getter]
    fn cells<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.cells)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.get_cell")]
    #[pyo3(text_signature = "($self, node_id, period)")]
    fn get_cell<'py>(
        &self,
        py: Python<'py>,
        node_id: &str,
        period: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let pid = parse_period_id(period)?;
        self.inner
            .get_cell(node_id, &pid)
            .map(|cell| crate::bindings::json_bridge::serde_to_py(py, cell))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.provenance")]
    #[getter]
    fn provenance<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .provenance
            .as_ref()
            .map(|provenance| crate::bindings::json_bridge::serde_to_py(py, provenance))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.rollup_provenance")]
    #[getter]
    fn rollup_provenance<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .rollup_provenance
            .as_ref()
            .map(|provenance| crate::bindings::json_bridge::serde_to_py(py, provenance))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.normalizations")]
    #[getter]
    fn normalizations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.normalizations)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.check_report")]
    #[getter]
    fn check_report(&self) -> Option<super::checks::PyCheckReport> {
        self.inner
            .check_report
            .clone()
            .map(|inner| super::checks::PyCheckReport { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.cs_cashflows")]
    #[getter]
    fn cs_cashflows(&self) -> Option<PyCapitalStructureCashflows> {
        self.inner
            .cs_cashflows
            .clone()
            .map(|inner| PyCapitalStructureCashflows { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.numeric_series")]
    #[pyo3(text_signature = "($self, node_id)")]
    fn numeric_series<'py>(
        &self,
        py: Python<'py>,
        node_id: &str,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        match self.inner.numeric_series(node_id) {
            Some(period_map) => {
                let dict = PyDict::new(py);
                for (pid, val) in period_map {
                    dict.set_item(pid.to_string(), val)?;
                }
                Ok(Some(dict))
            }
            None => Ok(None),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.to_series")]
    #[pyo3(text_signature = "($self, node_id)")]
    fn to_series(&self, node_id: &str) -> PyResult<PyLabeledSeries> {
        let period_map = self
            .inner
            .get_node(node_id)
            .ok_or_else(|| crate::errors::key_error(format!("unknown node: {node_id:?}")))?;
        let labels: Vec<String> = period_map.keys().map(ToString::to_string).collect();
        let values: Vec<Option<f64>> = period_map.values().map(|cell| cell.numeric()).collect();
        Ok(PyLabeledSeries::from_opt_f64(node_id, labels, values)?.with_index_name("period_id"))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.to_dated_schedule")]
    #[pyo3(text_signature = "($self, node_id, convention)")]
    fn to_dated_schedule<'py>(
        &self,
        py: Python<'py>,
        node_id: &str,
        convention: &str,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let convention = convention
            .parse::<PeriodDateConvention>()
            .map_err(statements_to_py)?;
        self.inner
            .to_dated_schedule(node_id, convention)
            .map_err(statements_to_py)?
            .into_iter()
            .map(|row| {
                let out = PyDict::new(py);
                out.set_item("date", date_to_py(py, row.date)?)?;
                out.set_item("period_id", row.period_id.to_string())?;
                out.set_item(
                    "cell",
                    crate::bindings::json_bridge::serde_to_py(py, &row.cell)?,
                )?;
                Ok(out)
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.to_pricing_flows")]
    #[pyo3(text_signature = "($self, selection)")]
    fn to_pricing_flows<'py>(
        &self,
        py: Python<'py>,
        selection: &Bound<'py, PyAny>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        let selection: finstack_quant_statements::evaluator::PricingFlowSelection =
            crate::bindings::module_utils::py_to_serde(py, selection, "pricing flow selection")?;
        self.inner
            .to_pricing_flows(&selection)
            .map_err(statements_to_py)?
            .into_iter()
            .map(|(date, inner)| Ok((date_to_py(py, date)?, PyMoney { inner })))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.node_ids")]
    #[pyo3(text_signature = "($self)")]
    fn node_ids(&self) -> Vec<String> {
        self.inner.cells.keys().cloned().collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.node_count")]
    #[getter]
    fn node_count(&self) -> usize {
        self.inner.node_count()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.num_periods")]
    #[getter]
    fn num_periods(&self) -> usize {
        self.inner.meta.num_periods
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.eval_time_ms")]
    #[getter]
    fn eval_time_ms(&self) -> Option<u64> {
        self.inner.meta.eval_time_ms
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.warning_count")]
    #[getter]
    fn warning_count(&self) -> usize {
        self.inner.warning_count()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.warnings")]
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.meta.warnings)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.numeric_mode")]
    #[getter]
    fn numeric_mode(&self) -> super::types::PyNumericMode {
        super::types::PyNumericMode {
            inner: self.inner.meta.numeric_mode,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.parallel")]
    #[getter]
    fn parallel(&self) -> bool {
        self.inner.meta.parallel
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.to_arrow")]
    #[pyo3(signature = (orient = "long"))]
    #[pyo3(text_signature = "($self, orient='long')")]
    fn to_arrow(&self, orient: &str) -> PyResult<PyArrowTable> {
        self.to_arrow_table(orient)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.to_pandas")]
    #[pyo3(signature = (orient = "long"))]
    #[pyo3(text_signature = "($self, orient='long')")]
    fn to_pandas<'py>(&self, py: Python<'py>, orient: &str) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.to_arrow_table(orient)?)?;
        let df = PyArrowTable::to_pandas(&table, py)?;
        if orient == "wide" {
            df.call_method1("set_index", ("period_id",))?.getattr("T")
        } else {
            Ok(df)
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.to_polars")]
    #[pyo3(signature = (orient = "long"))]
    #[pyo3(text_signature = "($self, orient='long')")]
    fn to_polars<'py>(&self, py: Python<'py>, orient: &str) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.to_arrow_table(orient)?)?;
        PyArrowTable::to_polars(&table, py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "StatementResult.to_pyarrow")]
    #[pyo3(signature = (orient = "long"))]
    #[pyo3(text_signature = "($self, orient='long')")]
    fn to_pyarrow<'py>(&self, py: Python<'py>, orient: &str) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.to_arrow_table(orient)?)?;
        PyArrowTable::to_pyarrow(&table, py)
    }

    #[pyo3(signature = (requested_schema = None))]
    fn __arrow_c_stream__<'py>(
        &self,
        py: Python<'py>,
        requested_schema: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyCapsule>> {
        let _ = requested_schema;
        self.to_arrow_table("long")?.arrow_c_stream(py)
    }

    fn __arrow_c_schema__<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Bound<'py, pyo3::types::PyCapsule>> {
        self.to_arrow_table("long")?.arrow_c_schema(py)
    }

    fn _repr_html_(&self) -> Option<String> {
        self.to_arrow_table("wide").ok().map(|t| t.render_html())
    }

    fn __repr__(&self) -> String {
        format!(
            "StatementResult(nodes={}, periods={})",
            self.inner.cells.len(),
            self.inner.meta.num_periods
        )
    }
}

impl PyStatementResult {
    fn to_arrow_table(&self, orient: &str) -> PyResult<PyArrowTable> {
        match orient {
            "long" => {
                let table = self.inner.to_table_long().map_err(statements_to_py)?;
                PyArrowTable::from_envelope(&table)
            }
            "wide" => {
                let table = self.inner.to_table_wide().map_err(statements_to_py)?;
                PyArrowTable::from_envelope(&table)
            }
            other => Err(crate::errors::value_error(format!(
                "orient must be 'long' or 'wide', got {other:?}"
            ))),
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "Evaluator")]
#[pyclass(
    name = "Evaluator",
    module = "finstack_quant.statements",
    skip_from_py_object
)]
pub struct PyEvaluator {
    inner: finstack_quant_statements::evaluator::Evaluator,
}

#[pymethods]
impl PyEvaluator {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "Evaluator.__init__")]
    #[new]
    #[pyo3(text_signature = "()")]
    fn new() -> Self {
        Self {
            inner: finstack_quant_statements::evaluator::Evaluator::new(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "Evaluator.with_checks")]
    #[pyo3(text_signature = "($self, suite_spec)")]
    fn with_checks<'py>(
        mut slf: PyRefMut<'py, Self>,
        suite_spec: PyRef<'_, super::checks::PyCheckSuiteSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let suite = suite_spec.inner.resolve().map_err(statements_to_py)?;
        let evaluator = std::mem::replace(
            &mut slf.inner,
            finstack_quant_statements::evaluator::Evaluator::new(),
        );
        slf.inner = evaluator.with_checks(suite);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "Evaluator.evaluate")]
    #[pyo3(text_signature = "($self, model)")]
    fn evaluate(
        &mut self,
        py: Python<'_>,
        model: PyRef<'_, PyFinancialModelSpec>,
    ) -> PyResult<PyStatementResult> {
        let model = &model.inner;
        let model_inner: &finstack_quant_statements::types::FinancialModelSpec = model;
        let evaluator = &mut self.inner;
        let result = py
            .detach(|| evaluator.evaluate(model_inner))
            .map_err(statements_to_py)?;
        Ok(PyStatementResult { inner: result })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "Evaluator.evaluate_with_market")]
    #[pyo3(text_signature = "($self, model, market, as_of, observation_cutoff)")]
    fn evaluate_with_market(
        &mut self,
        py: Python<'_>,
        model: PyRef<'_, PyFinancialModelSpec>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        observation_cutoff: &Bound<'_, PyAny>,
    ) -> PyResult<PyStatementResult> {
        let as_of = py_to_date(as_of)?;
        let cutoff = extract_observation_cutoff(observation_cutoff)?;
        let model = &model.inner;
        let market = &market.inner;
        let model_inner: &finstack_quant_statements::types::FinancialModelSpec = model;
        let market_inner: &finstack_quant_core::market_data::context::MarketContext = market;
        let evaluator = &mut self.inner;
        let result = py
            .detach(|| evaluator.evaluate_with_market(model_inner, market_inner, as_of, cutoff))
            .map_err(statements_to_py)?;
        Ok(PyStatementResult { inner: result })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._evaluator", "Evaluator.evaluate_monte_carlo")]
    #[pyo3(signature = (model, config, market=None, as_of=None, observation_cutoff=None))]
    fn evaluate_monte_carlo(
        &mut self,
        py: Python<'_>,
        model: PyRef<'_, PyFinancialModelSpec>,
        config: PyRef<'_, PyMonteCarloConfig>,
        market: Option<PyRef<'_, PyMarketContext>>,
        as_of: Option<&Bound<'_, PyAny>>,
        observation_cutoff: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyMonteCarloResults> {
        use finstack_quant_statements::evaluator::MonteCarloContext;

        let model = &model.inner;
        let config = config.inner.clone();
        let model_inner: &finstack_quant_statements::types::FinancialModelSpec = model;
        let run = match (market.as_ref(), as_of) {
            (Some(market), Some(as_of)) => {
                let cutoff = observation_cutoff
                    .map(extract_observation_cutoff)
                    .transpose()?
                    .unwrap_or(ObservationCutoff::FullSnapshot);
                Some((&market.inner, py_to_date(as_of)?, cutoff))
            }
            (None, None) if observation_cutoff.is_none() => None,
            _ => {
                return Err(crate::errors::value_error(
                    "evaluate_monte_carlo: give `market` and `as_of` together; \
                     `observation_cutoff` needs both",
                ));
            }
        };
        let context = run.as_ref().map(|(market, as_of, cutoff)| {
            let market: &finstack_quant_core::market_data::context::MarketContext = market;
            MonteCarloContext {
                market,
                as_of: *as_of,
                cutoff: *cutoff,
            }
        });
        let evaluator = &mut self.inner;
        let inner = py
            .detach(|| evaluator.evaluate_monte_carlo(model_inner, &config, context))
            .map_err(statements_to_py)?;
        Ok(PyMonteCarloResults { inner })
    }

    fn __repr__(&self) -> String {
        "Evaluator()".to_string()
    }
}

/// Register evaluator classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyStatementResult>()?;
    m.add_class::<PyEvaluator>()?;
    Ok(())
}
