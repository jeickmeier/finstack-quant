//! Portfolio-level P&L attribution bindings.

use crate::bindings::attribution::{extract_attribution_method, pnl_attribution::PyPnlAttribution};
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::portfolio::container::PyPortfolio;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "ReconciliationReport")]
#[pyclass(
    name = "ReconciliationReport",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyReconciliationReport {
    pub(crate) inner: finstack_quant_portfolio::attribution::ReconciliationReport,
}

wire_methods!(
    PyReconciliationReport,
    finstack_quant_portfolio::attribution::ReconciliationReport,
    "ReconciliationReport",
    module = "finstack_quant.portfolio._attribution"
);
py_getters!(PyReconciliationReport("ReconciliationReport", module = "finstack_quant.portfolio._attribution") |s| {
    closure_error -> f64 = s.inner.closure_error;
    is_reconciled -> bool = s.inner.is_reconciled;
    tolerance -> f64 = s.inner.tolerance;
});
serde_repr!(PyReconciliationReport, "ReconciliationReport");

impl PyReconciliationReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyReconciliationReport,
    "ReconciliationReport",
    module = "finstack_quant.portfolio._attribution"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution")]
#[pyclass(
    name = "PortfolioAttribution",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyPortfolioAttribution {
    inner: finstack_quant_portfolio::attribution::PortfolioAttribution,
}

plot_accessor!(
    PyPortfolioAttribution,
    "PortfolioAttribution",
    module = "finstack_quant.portfolio._attribution"
);

wire_methods!(
    PyPortfolioAttribution,
    finstack_quant_portfolio::attribution::PortfolioAttribution,
    "PortfolioAttribution",
    module = "finstack_quant.portfolio._attribution"
);
py_getters!(PyPortfolioAttribution("PortfolioAttribution", module = "finstack_quant.portfolio._attribution") |s| {
    total_pnl -> PyMoney = PyMoney::from_inner(s.inner.total_pnl);
    carry -> PyMoney = PyMoney::from_inner(s.inner.carry);
    rates_curves_pnl -> PyMoney = PyMoney::from_inner(s.inner.rates_curves_pnl);
    credit_curves_pnl -> PyMoney = PyMoney::from_inner(s.inner.credit_curves_pnl);
    inflation_curves_pnl -> PyMoney = PyMoney::from_inner(s.inner.inflation_curves_pnl);
    correlations_pnl -> PyMoney = PyMoney::from_inner(s.inner.correlations_pnl);
    fx_pnl -> PyMoney = PyMoney::from_inner(s.inner.fx_pnl);
    fx_translation_pnl -> PyMoney = PyMoney::from_inner(s.inner.fx_translation_pnl);
    cross_factor_pnl -> PyMoney = PyMoney::from_inner(s.inner.cross_factor_pnl);
    vol_pnl -> PyMoney = PyMoney::from_inner(s.inner.vol_pnl);
    model_params_pnl -> PyMoney = PyMoney::from_inner(s.inner.model_params_pnl);
    market_scalars_pnl -> PyMoney = PyMoney::from_inner(s.inner.market_scalars_pnl);
    residual -> PyMoney = PyMoney::from_inner(s.inner.residual);
    result_invalid -> bool = s.inner.result_invalid;
    notes -> Vec<String> = s.inner.notes.clone();
});
serde_getters!(
    PyPortfolioAttribution(
        "PortfolioAttribution",
        module = "finstack_quant.portfolio._attribution"
    ) | s
        | {
            fx_policy = &s.inner.fx_policy;
        }
);
py_py_getters!(PyPortfolioAttribution("PortfolioAttribution", module = "finstack_quant.portfolio._attribution") |s, py, 'py| {
    by_position -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (id, attribution) in &s.inner.by_position {
            out.set_item(
                id.as_str(),
                PyPnlAttribution {
                    inner: attribution.clone(),
                },
            )?;
        }
        Ok(out)
    };
});
serde_repr!(PyPortfolioAttribution, "PortfolioAttribution");

impl PyPortfolioAttribution {
    pub(super) fn from_inner(
        inner: finstack_quant_portfolio::attribution::PortfolioAttribution,
    ) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPortfolioAttribution {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.reconciliation_check")]
    #[pyo3(text_signature = "($self, tolerance)")]
    fn reconciliation_check(&self, tolerance: f64) -> PyReconciliationReport {
        PyReconciliationReport {
            inner: self.inner.reconciliation_check(tolerance),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.compare")]
    #[staticmethod]
    #[pyo3(text_signature = "(attributions)")]
    fn compare(attributions: Vec<PyRef<'_, Self>>) -> PyResult<PyArrowTable> {
        let table = finstack_quant_portfolio::attribution::PortfolioAttribution::compare(
            attributions.iter().map(|attribution| &attribution.inner),
        )
        .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.to_position_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .to_position_table()
                .map_err(crate::errors::core_to_py)?,
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.pct_of_total")]
    #[pyo3(text_signature = "($self, amount)")]
    fn pct_of_total(&self, amount: f64) -> Option<f64> {
        self.inner.pct_of_total(amount)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.explained_pct_of_total")]
    #[pyo3(text_signature = "($self)")]
    fn explained_pct_of_total(&self) -> Option<f64> {
        self.inner.explained_pct_of_total()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.pct_of_total_by_bucket")]
    #[pyo3(text_signature = "($self)")]
    fn pct_of_total_by_bucket<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.pct_of_total_by_bucket())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.explain")]
    #[pyo3(text_signature = "($self)")]
    fn explain(&self) -> String {
        self.inner.explain()
    }
}

impl PyPortfolioAttribution {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPortfolioAttribution,
    "PortfolioAttribution",
    module = "finstack_quant.portfolio._attribution"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "attribute_portfolio_pnl")]
#[pyfunction]
#[pyo3(signature = (portfolio, market_t0, market_t1, as_of_t0, as_of_t1, method, config=None))]
fn attribute_portfolio_pnl(
    portfolio: PyRef<'_, PyPortfolio>,
    market_t0: PyRef<'_, PyMarketContext>,
    market_t1: PyRef<'_, PyMarketContext>,
    as_of_t0: &Bound<'_, PyAny>,
    as_of_t1: &Bound<'_, PyAny>,
    method: &Bound<'_, PyAny>,
    config: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyPortfolioAttribution> {
    let py = portfolio.py();
    let portfolio = &portfolio.inner;
    let market_t0 = &market_t0.inner;
    let market_t1 = &market_t1.inner;
    let as_of_t0 = crate::bindings::date_utils::py_to_date(as_of_t0)?;
    let as_of_t1 = crate::bindings::date_utils::py_to_date(as_of_t1)?;

    let method = extract_attribution_method(method, "attribution method")?;
    let config = config
        .filter(|config| !config.is_none())
        .map(|config| {
            extract_typed_or_serde(config, "finstack config", |config: &PyFinstackConfig| {
                config.inner.clone()
            })
        })
        .transpose()?
        .unwrap_or_default();

    let result = py
        .detach(|| {
            finstack_quant_portfolio::attribution::attribute_portfolio_pnl(
                portfolio, market_t0, market_t1, as_of_t0, as_of_t1, &config, method,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioAttribution::from_inner(result))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "ReportingBasis")]
#[pyclass(name = "ReportingBasis", module = "finstack_quant.portfolio", frozen)]
pub(crate) struct PyReportingBasis {
    pub(crate) inner: finstack_quant_portfolio::attribution::ReportingBasis,
}

serde_repr!(PyReportingBasis, "ReportingBasis");

wire_methods!(
    PyReportingBasis,
    finstack_quant_portfolio::attribution::ReportingBasis,
    "ReportingBasis",
    module = "finstack_quant.portfolio._attribution"
);

py_getters!(PyReportingBasis("ReportingBasis", module = "finstack_quant.portfolio._attribution") |s| {
    portfolio_series_id -> String = s.inner.portfolio_series_id.clone();
    benchmark_series_id -> String = s.inner.benchmark_series_id.clone();
    return_policy -> String = s.inner.return_policy.clone();
    valuation -> String = s.inner.valuation.clone();
    fx -> String = s.inner.fx.clone();
    fees -> String = s.inner.fees.clone();
});

#[pymethods]
impl PyReportingBasis {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "ReportingBasis.__init__")]
    #[new]
    fn new(
        portfolio_series_id: String,
        benchmark_series_id: String,
        return_policy: String,
        valuation: String,
        fx: String,
        fees: String,
    ) -> Self {
        Self {
            inner: finstack_quant_portfolio::attribution::ReportingBasis {
                portfolio_series_id,
                benchmark_series_id,
                return_policy,
                valuation,
                fx,
                fees,
            },
        }
    }
}

pub fn register(_py: Python<'_>, module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyPortfolioAttribution>()?;
    module.add_class::<PyReconciliationReport>()?;
    module.add_class::<PyReportingBasis>()?;
    module.add_function(pyo3::wrap_pyfunction!(attribute_portfolio_pnl, module)?)?;
    Ok(())
}
