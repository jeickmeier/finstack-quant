//! Portfolio-level P&L attribution bindings.

use crate::bindings::attribution::{extract_attribution_method, pnl_attribution::PyPnlAttribution};
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::tabular_methods;
use crate::bindings::module_utils::extract_typed_or_serde;
use crate::bindings::portfolio::container::PyPortfolio;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "ReconciliationReport")]
#[pyclass(
    name = "ReconciliationReport",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyReconciliationReport {
    pub(crate) inner: finstack_quant_portfolio::attribution::ReconciliationReport,
}

crate::bindings::macros::wire_methods!(
    PyReconciliationReport,
    finstack_quant_portfolio::attribution::ReconciliationReport,
    "ReconciliationReport",
    module = "finstack_quant.portfolio._attribution"
);

#[pymethods]
impl PyReconciliationReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "ReconciliationReport.total_residual")]
    #[getter]
    fn total_residual(&self) -> f64 {
        self.inner.total_residual
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "ReconciliationReport.is_reconciled")]
    #[getter]
    fn is_reconciled(&self) -> bool {
        self.inner.is_reconciled
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "ReconciliationReport.tolerance")]
    #[getter]
    fn tolerance(&self) -> f64 {
        self.inner.tolerance
    }

    fn __repr__(&self) -> String {
        format!(
            "ReconciliationReport(total_residual={}, is_reconciled={}, tolerance={})",
            self.inner.total_residual,
            if self.inner.is_reconciled {
                "True"
            } else {
                "False"
            },
            self.inner.tolerance,
        )
    }
}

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
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyPortfolioAttribution {
    inner: finstack_quant_portfolio::attribution::PortfolioAttribution,
}

crate::bindings::macros::wire_methods!(
    PyPortfolioAttribution,
    finstack_quant_portfolio::attribution::PortfolioAttribution,
    "PortfolioAttribution",
    module = "finstack_quant.portfolio._attribution"
);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.by_position")]
    #[getter]
    fn by_position<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (id, attribution) in &self.inner.by_position {
            out.set_item(
                id.as_str(),
                PyPnlAttribution {
                    inner: attribution.clone(),
                },
            )?;
        }
        Ok(out)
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.total_pnl")]
    #[getter]
    fn total_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.carry")]
    #[getter]
    fn carry(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.carry)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.rates_curves_pnl")]
    #[getter]
    fn rates_curves_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.rates_curves_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.credit_curves_pnl")]
    #[getter]
    fn credit_curves_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.credit_curves_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.inflation_curves_pnl")]
    #[getter]
    fn inflation_curves_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.inflation_curves_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.correlations_pnl")]
    #[getter]
    fn correlations_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.correlations_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.fx_pnl")]
    #[getter]
    fn fx_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.fx_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.fx_translation_pnl")]
    #[getter]
    fn fx_translation_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.fx_translation_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.cross_factor_pnl")]
    #[getter]
    fn cross_factor_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.cross_factor_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.vol_pnl")]
    #[getter]
    fn vol_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.vol_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.model_params_pnl")]
    #[getter]
    fn model_params_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.model_params_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.market_scalars_pnl")]
    #[getter]
    fn market_scalars_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.market_scalars_pnl)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.residual")]
    #[getter]
    fn residual(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.residual)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._attribution", "PortfolioAttribution.result_invalid")]
    #[getter]
    fn result_invalid(&self) -> bool {
        self.inner.result_invalid
    }

    fn __repr__(&self) -> String {
        format!(
            "PortfolioAttribution(total_pnl={}, positions={}, result_invalid={})",
            self.inner.total_pnl,
            self.inner.by_position.len(),
            self.inner.result_invalid,
        )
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

    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_t0_ref: &finstack_quant_core::market_data::context::MarketContext = market_t0;
    let market_t1_ref: &finstack_quant_core::market_data::context::MarketContext = market_t1;
    let result = py
        .detach(|| {
            finstack_quant_portfolio::attribution::attribute_portfolio_pnl(
                portfolio_ref,
                market_t0_ref,
                market_t1_ref,
                as_of_t0,
                as_of_t1,
                &config,
                method,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioAttribution::from_inner(result))
}

pub fn register(_py: Python<'_>, module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyPortfolioAttribution>()?;
    module.add_class::<PyReconciliationReport>()?;
    module.add_function(pyo3::wrap_pyfunction!(attribute_portfolio_pnl, module)?)?;
    Ok(())
}
