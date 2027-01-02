//! Python bindings for scenario application and scenario P&L.

use crate::bindings::attribution::extract_attribution_method;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::models::factor::risk::PyPositionRiskSource;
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
    frozen
)]
pub struct PyScenarioRevalueView {
    inner: finstack_quant_portfolio::scenarios::ScenarioRevalueView,
}

serde_repr!(PyScenarioRevalueView, "ScenarioRevalueView");
wire_methods!(
    PyScenarioRevalueView,
    finstack_quant_portfolio::scenarios::ScenarioRevalueView,
    "ScenarioRevalueView",
    module = "finstack_quant.portfolio._scenarios"
);
py_getters!(PyScenarioRevalueView("ScenarioRevalueView", module = "finstack_quant.portfolio._scenarios") |s| {
    valuation -> PyPortfolioValuation = PyPortfolioValuation::from_inner(s.inner.valuation.clone());
    report -> PyApplicationReport = PyApplicationReport {
        inner: s.inner.report.clone(),
    };
});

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
    let options = crate::bindings::json_bridge::opt_py_to_serde::<
        finstack_quant_portfolio::valuation::PortfolioValuationOptions,
    >(py, options, "PortfolioValuationOptions")?;
    let config = finstack_quant_core::config::FinstackConfig::default();
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::scenarios::apply_scenario_and_revalue(
                portfolio,
                &scenario,
                market,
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
    frozen
)]
pub struct PyScenarioAttributionView {
    inner: finstack_quant_portfolio::scenarios::ScenarioAttributionView,
}

serde_repr!(PyScenarioAttributionView, "ScenarioAttributionView");
wire_methods!(
    PyScenarioAttributionView,
    finstack_quant_portfolio::scenarios::ScenarioAttributionView,
    "ScenarioAttributionView",
    module = "finstack_quant.portfolio._scenarios"
);
py_getters!(PyScenarioAttributionView("ScenarioAttributionView", module = "finstack_quant.portfolio._scenarios") |s| {
    revaluation -> PyScenarioRevalueView = PyScenarioRevalueView {
        inner: s.inner.revaluation.clone(),
    };
    market_attribution -> super::attribution::PyPortfolioAttribution =
        super::attribution::PyPortfolioAttribution::from_inner(s.inner.market_attribution.clone());
    contract_pnl -> PyScenarioPnl = PyScenarioPnl {
        inner: s.inner.contract_pnl.clone(),
    };
    mark_pnl -> PyScenarioPnl = PyScenarioPnl {
        inner: s.inner.mark_pnl.clone(),
    };
    total_pnl -> crate::bindings::core::money::PyMoney =
        crate::bindings::core::money::PyMoney::from_inner(s.inner.total_pnl);
});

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
    let scenario = &scenario.inner;
    let market = &market.inner;
    let method = method
        .filter(|value| !value.is_none())
        .map(|value| extract_attribution_method(value, "method"))
        .transpose()?
        .unwrap_or_default();
    let config = finstack_quant_core::config::FinstackConfig::default();
    py.detach(|| {
        finstack_quant_portfolio::scenarios::attribute_scenario_pnl(
            portfolio, scenario, market, &config, &method,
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
) -> PyResult<Vec<PyScenarioPnlBatchItem>> {
    let portfolio = &portfolio.inner;
    let scenarios: Vec<finstack_quant_scenarios::ScenarioSpec> =
        scenarios.iter().map(|spec| spec.inner.clone()).collect();
    let market = &market.inner;
    let config = finstack_quant_core::config::FinstackConfig::default();

    let results = py
        .detach(|| {
            finstack_quant_portfolio::scenarios::scenario_pnl(
                portfolio, &scenarios, market, &config,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(results
        .into_iter()
        .map(|inner| PyScenarioPnlBatchItem { inner })
        .collect())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "historical_risk_source")]
#[pyfunction]
#[pyo3(signature = (batch, position_ids))]
fn historical_risk_source(
    batch: Vec<PyRef<'_, PyScenarioPnlBatchItem>>,
    position_ids: Vec<String>,
) -> PyResult<PyPositionRiskSource> {
    let batch: Vec<finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem> =
        batch.iter().map(|item| item.inner.clone()).collect();
    let position_ids: Vec<finstack_quant_portfolio::types::PositionId> = position_ids
        .into_iter()
        .map(finstack_quant_portfolio::types::PositionId::new)
        .collect();
    finstack_quant_portfolio::scenarios::historical_risk_source(&batch, &position_ids)
        .map(|inner| PyPositionRiskSource { inner })
        .map_err(portfolio_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnl")]
#[pyclass(name = "ScenarioPnl", module = "finstack_quant.portfolio", frozen)]
#[derive(Clone)]
pub struct PyScenarioPnl {
    pub(crate) inner: finstack_quant_portfolio::scenarios::ScenarioPnl,
}

plot_accessor!(
    PyScenarioPnl,
    "ScenarioPnl",
    module = "finstack_quant.portfolio._scenarios"
);

wire_methods!(
    PyScenarioPnl,
    finstack_quant_portfolio::scenarios::ScenarioPnl,
    "ScenarioPnl",
    module = "finstack_quant.portfolio._scenarios"
);
py_getters!(PyScenarioPnl("ScenarioPnl", module = "finstack_quant.portfolio._scenarios") |s| {
    total -> f64 = s.inner.total.amount();
    currency -> String = s.inner.total.currency().to_string();
    base_value -> f64 = s.inner.base_value.amount();
});
py_py_getters!(PyScenarioPnl("ScenarioPnl", module = "finstack_quant.portfolio._scenarios") |s, py, 'py| {
    by_position -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (id, money) in &s.inner.by_position {
            out.set_item(id.as_str(), money.amount())?;
        }
        Ok(out)
    };
});
serde_repr!(PyScenarioPnl, "ScenarioPnl");

#[pymethods]
impl PyScenarioPnl {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnl.total_return")]
    fn total_return(&self) -> PyResult<f64> {
        self.inner.total_return().map_err(portfolio_to_py)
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
    frozen
)]
#[derive(Clone)]
pub struct PyScenarioPnlBatchItem {
    pub(crate) inner: finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem,
}

wire_methods!(
    PyScenarioPnlBatchItem,
    finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem,
    "ScenarioPnlBatchItem",
    module = "finstack_quant.portfolio._scenarios"
);
py_getters!(PyScenarioPnlBatchItem("ScenarioPnlBatchItem", module = "finstack_quant.portfolio._scenarios") |s| {
    scenario_id -> String = s.inner.scenario_id.clone();
    scenario_name -> Option<String> = s.inner.scenario_name.clone();
    pnl -> PyScenarioPnl = PyScenarioPnl {
        inner: s.inner.pnl.clone(),
    };
    report -> PyApplicationReport = PyApplicationReport {
        inner: s.inner.report.clone(),
    };
});
serde_getters!(
    PyScenarioPnlBatchItem(
        "ScenarioPnlBatchItem",
        module = "finstack_quant.portfolio._scenarios"
    ) | s
        | {
            reconciliation = &s.inner.reconciliation;
        }
);
serde_repr!(PyScenarioPnlBatchItem, "ScenarioPnlBatchItem");

impl PyScenarioPnlBatchItem {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

#[pymethods]
impl PyScenarioPnlBatchItem {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnlBatchItem.concat")]
    #[staticmethod]
    #[pyo3(text_signature = "(items)")]
    fn concat(items: Vec<PyRef<'_, Self>>) -> PyResult<PyArrowTable> {
        let table = finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem::concat(
            items.iter().map(|item| &item.inner),
        )
        .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._scenarios", "ScenarioPnlBatchItem.concat_warnings")]
    #[staticmethod]
    #[pyo3(text_signature = "(items)")]
    fn concat_warnings(items: Vec<PyRef<'_, Self>>) -> PyResult<PyArrowTable> {
        let table = finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem::concat_warnings(
            items.iter().map(|item| &item.inner),
        )
        .map_err(crate::errors::core_to_py)?;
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
    m.add_function(pyo3::wrap_pyfunction!(historical_risk_source, m)?)?;
    Ok(())
}
