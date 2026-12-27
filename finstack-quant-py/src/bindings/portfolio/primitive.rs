//! Portfolio-wide primitive exposure look-through
//! (`finstack_quant_portfolio::primitive::primitive_exposures`).

use pyo3::prelude::*;

use finstack_quant_portfolio::primitive::PortfolioPrimitiveExposureReport;
use finstack_quant_valuations::metrics::MetricId;

use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::portfolio::container::PyPortfolio;
use crate::errors::{core_to_py, portfolio_to_py};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "PortfolioPrimitiveExposureReport")]
#[pyclass(
    name = "PortfolioPrimitiveExposureReport",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyPortfolioPrimitiveExposureReport {
    pub(crate) inner: PortfolioPrimitiveExposureReport,
}

wire_methods!(
    PyPortfolioPrimitiveExposureReport,
    PortfolioPrimitiveExposureReport,
    "PortfolioPrimitiveExposureReport",
    module = "finstack_quant.portfolio._primitive"
);
py_getters!(PyPortfolioPrimitiveExposureReport("PortfolioPrimitiveExposureReport", module = "finstack_quant.portfolio._primitive") |s| {
    base_currency -> String = s.inner.base_currency.to_string();
    path_count -> usize = s.inner.paths.len();
    aggregate_count -> usize = s.inner.aggregates.len();
});
serde_getters!(
    PyPortfolioPrimitiveExposureReport(
        "PortfolioPrimitiveExposureReport",
        module = "finstack_quant.portfolio._primitive"
    ) | s
        | {
            paths = &s.inner.paths;
            aggregates = &s.inner.aggregates;
        }
);
serde_repr!(
    PyPortfolioPrimitiveExposureReport,
    "PortfolioPrimitiveExposureReport"
);

#[pymethods]
impl PyPortfolioPrimitiveExposureReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "PortfolioPrimitiveExposureReport.to_paths_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_paths_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_paths_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

impl PyPortfolioPrimitiveExposureReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPortfolioPrimitiveExposureReport,
    "PortfolioPrimitiveExposureReport",
    module = "finstack_quant.portfolio._primitive"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "primitive_exposures")]
#[pyfunction]
#[pyo3(signature = (portfolio, market, metrics, config=None))]
fn primitive_exposures(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    metrics: Vec<String>,
    config: Option<PyRef<'_, PyFinstackConfig>>,
) -> PyResult<PyPortfolioPrimitiveExposureReport> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let default_config;
    let config = match &config {
        Some(cfg) => &cfg.inner,
        None => {
            default_config = finstack_quant_core::config::FinstackConfig::default();
            &default_config
        }
    };
    let metrics = metrics
        .into_iter()
        .map(MetricId::try_from)
        .collect::<Result<Vec<_>, _>>()
        .map_err(core_to_py)?;
    py.detach(move || {
        finstack_quant_portfolio::primitive::primitive_exposures(
            portfolio, market, config, &metrics,
        )
    })
    .map(|inner| PyPortfolioPrimitiveExposureReport { inner })
    .map_err(portfolio_to_py)
}

/// Register the primitive exposure report class and function.
pub(super) fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolioPrimitiveExposureReport>()?;
    m.add_function(wrap_pyfunction!(primitive_exposures, m)?)?;
    Ok(())
}
