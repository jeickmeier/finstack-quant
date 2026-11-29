//! Python bindings for scenario application and scenario P&L.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::macros::tabular_methods;
use crate::bindings::portfolio::container::PyPortfolio;
use crate::bindings::portfolio::valuation::PyPortfolioValuation;
use crate::bindings::scenarios::engine::PyApplicationReport;
use crate::bindings::scenarios::spec::PyScenarioSpec;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyDict;
use pyo3::types::PyModule;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioRevalueView")]
#[pyclass(
    name = "ScenarioRevalueView",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
pub struct PyScenarioRevalueView {
    inner: finstack_quant_portfolio::scenarios::ScenarioRevalueView,
}

crate::bindings::macros::serde_repr!(PyScenarioRevalueView, "ScenarioRevalueView");

#[pymethods]
impl PyScenarioRevalueView {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioRevalueView.valuation")]
    fn valuation(&self) -> PyPortfolioValuation {
        PyPortfolioValuation::from_inner(self.inner.valuation.clone())
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioRevalueView.report")]
    fn report(&self) -> PyApplicationReport {
        PyApplicationReport {
            inner: self.inner.report.clone(),
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "apply_scenario_and_revalue")]
#[pyfunction]
#[pyo3(signature = (portfolio, scenario, market, *, options=None))]
fn apply_scenario_and_revalue(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    scenario: PyRef<'_, PyScenarioSpec>,
    market: PyRef<'_, PyMarketContext>,
    options: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyScenarioRevalueView> {
    let portfolio = &portfolio.inner;
    let scenario = scenario.inner.clone();
    let market = &market.inner;
    let options = crate::bindings::module_utils::opt_py_to_serde::<
        finstack_quant_portfolio::valuation::PortfolioValuationOptions,
    >(py, options, "PortfolioValuationOptions")?;
    let config = finstack_quant_core::config::FinstackConfig::default();
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::scenarios::apply_scenario_and_revalue(
                portfolio_ref,
                &scenario,
                market_ref,
                &config,
                options.as_ref(),
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyScenarioRevalueView { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioAttributionView")]
#[pyclass(
    name = "ScenarioAttributionView",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
pub struct PyScenarioAttributionView {
    inner: finstack_quant_portfolio::scenarios::ScenarioAttributionView,
}

crate::bindings::macros::serde_repr!(PyScenarioAttributionView, "ScenarioAttributionView");

#[pymethods]
impl PyScenarioAttributionView {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioAttributionView.revaluation")]
    #[getter]
    fn revaluation(&self) -> PyScenarioRevalueView {
        PyScenarioRevalueView {
            inner: self.inner.revaluation.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioAttributionView.market_attribution")]
    #[getter]
    fn market_attribution(&self) -> super::attribution::PyPortfolioAttribution {
        super::attribution::PyPortfolioAttribution::from_inner(
            self.inner.market_attribution.clone(),
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioAttributionView.contract_pnl")]
    #[getter]
    fn contract_pnl(&self) -> PyScenarioPnl {
        PyScenarioPnl {
            inner: self.inner.contract_pnl.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioAttributionView.mark_pnl")]
    #[getter]
    fn mark_pnl(&self) -> PyScenarioPnl {
        PyScenarioPnl {
            inner: self.inner.mark_pnl.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioAttributionView.total_pnl")]
    #[getter]
    fn total_pnl(&self) -> crate::bindings::core::money::PyMoney {
        crate::bindings::core::money::PyMoney::from_inner(self.inner.total_pnl)
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "attribute_scenario_pnl")]
#[pyfunction]
#[pyo3(signature = (portfolio, scenario, market, *, method=None))]
fn attribute_scenario_pnl(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    scenario: PyRef<'_, PyScenarioSpec>,
    market: PyRef<'_, PyMarketContext>,
    method: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyScenarioAttributionView> {
    let portfolio = &portfolio.inner;
    let scenario = scenario.inner.clone();
    let market = &market.inner;
    let method: finstack_quant_attribution::AttributionMethod = method
        .filter(|value| !value.is_none())
        .map(|value| crate::bindings::module_utils::py_to_serde(py, value, "method"))
        .transpose()?
        .unwrap_or_default();
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let config = finstack_quant_core::config::FinstackConfig::default();
    py.detach(|| {
        finstack_quant_portfolio::scenarios::attribute_scenario_pnl(
            portfolio_ref,
            &scenario,
            market_ref,
            &config,
            &method,
        )
    })
    .map(|inner| PyScenarioAttributionView { inner })
    .map_err(portfolio_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "scenario_pnl")]
#[pyfunction]
#[pyo3(text_signature = "(portfolio, scenarios, market)")]
fn scenario_pnl(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    scenarios: Vec<PyRef<'_, PyScenarioSpec>>,
    market: PyRef<'_, PyMarketContext>,
) -> PyResult<Vec<crate::bindings::portfolio::scenarios::PyScenarioPnlBatchItem>> {
    let portfolio = &portfolio.inner;
    let scenarios: Vec<finstack_quant_scenarios::ScenarioSpec> =
        scenarios.iter().map(|spec| spec.inner.clone()).collect();
    let market = &market.inner;
    let config = finstack_quant_core::config::FinstackConfig::default();

    // Extract plain Rust references before detaching: the typed access
    // wrappers own PyRefs and are not Ungil, while their Rust inners are
    // Send + Sync. Parsing happens above, so the complete batch evaluation
    // releases the GIL without touching Python state.
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let results = py
        .detach(|| {
            finstack_quant_portfolio::scenarios::scenario_pnl(
                portfolio_ref,
                &scenarios,
                market_ref,
                &config,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(results
        .into_iter()
        .map(|inner| crate::bindings::portfolio::scenarios::PyScenarioPnlBatchItem { inner })
        .collect())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnl")]
#[pyclass(
    name = "ScenarioPnl",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyScenarioPnl {
    pub(crate) inner: finstack_quant_portfolio::scenarios::ScenarioPnl,
}

crate::bindings::macros::wire_methods!(
    PyScenarioPnl,
    finstack_quant_portfolio::scenarios::ScenarioPnl,
    "ScenarioPnl",
    module = "finstack_quant.portfolio._scenarios"
);

#[pymethods]
impl PyScenarioPnl {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnl.by_position")]
    #[getter]
    fn by_position<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (id, money) in &self.inner.by_position {
            out.set_item(id.as_str(), money.amount())?;
        }
        Ok(out)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnl.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let labels: Vec<String> = self
            .inner
            .by_position
            .keys()
            .map(ToString::to_string)
            .collect();
        let values: Vec<f64> = self
            .inner
            .by_position
            .values()
            .map(finstack_quant_core::money::Money::amount)
            .collect();
        PyLabeledSeries::from_f64("pnl", labels, values).map(|s| s.with_index_name("position_id"))
    }
}

impl PyScenarioPnl {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyScenarioPnl,
    "ScenarioPnl",
    module = "finstack_quant.portfolio._scenarios"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnlBatchItem")]
#[pyclass(
    name = "ScenarioPnlBatchItem",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyScenarioPnlBatchItem {
    pub(crate) inner: finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem,
}

crate::bindings::macros::wire_methods!(
    PyScenarioPnlBatchItem,
    finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem,
    "ScenarioPnlBatchItem",
    module = "finstack_quant.portfolio._scenarios"
);

#[pymethods]
impl PyScenarioPnlBatchItem {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnlBatchItem.pnl")]
    #[getter]
    fn pnl(&self) -> PyScenarioPnl {
        PyScenarioPnl {
            inner: self.inner.pnl.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnlBatchItem.report")]
    #[getter]
    fn report(&self) -> crate::bindings::scenarios::engine::PyApplicationReport {
        crate::bindings::scenarios::engine::PyApplicationReport {
            inner: self.inner.report.clone(),
        }
    }

    fn __repr__(&self) -> String {
        format!(
            "ScenarioPnlBatchItem(scenario_id={:?}, positions={})",
            self.inner.scenario_id,
            self.inner.pnl.by_position.len(),
        )
    }
}

impl PyScenarioPnlBatchItem {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyScenarioPnlBatchItem,
    "ScenarioPnlBatchItem",
    module = "finstack_quant.portfolio._scenarios"
);

/// Register the scenarios bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyScenarioRevalueView>()?;
    m.add_class::<PyScenarioAttributionView>()?;
    m.add_function(pyo3::wrap_pyfunction!(attribute_scenario_pnl, m)?)?;
    m.add_class::<PyScenarioPnl>()?;
    m.add_class::<PyScenarioPnlBatchItem>()?;
    m.add_function(pyo3::wrap_pyfunction!(apply_scenario_and_revalue, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(scenario_pnl, m)?)?;
    Ok(())
}

crate::bindings::macros::wire_methods!(
    PyScenarioRevalueView,
    finstack_quant_portfolio::scenarios::ScenarioRevalueView,
    "ScenarioRevalueView",
    module = "finstack_quant.portfolio._scenarios"
);

crate::bindings::macros::wire_methods!(
    PyScenarioAttributionView,
    finstack_quant_portfolio::scenarios::ScenarioAttributionView,
    "ScenarioAttributionView",
    module = "finstack_quant.portfolio._scenarios"
);

crate::bindings::macros::py_getters!(PyScenarioPnl |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnl.total")]
    total -> f64 = item.inner.total.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnl.currency")]
    currency -> String = item.inner.total.currency().to_string();
});

crate::bindings::macros::py_getters!(PyScenarioPnlBatchItem |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnlBatchItem.scenario_id")]
    scenario_id -> String = item.inner.scenario_id.clone();
});

crate::bindings::macros::serde_repr!(PyScenarioPnl, "ScenarioPnl");
