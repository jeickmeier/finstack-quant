//! Portfolio-wide primitive exposure look-through
//! (`finstack_quant_portfolio::primitive::primitive_exposures`).

use pyo3::prelude::*;

use finstack_quant_portfolio::primitive::PortfolioPrimitiveExposureReport;
use finstack_quant_valuations::metrics::MetricId;

use crate::bindings::core::currency::PyCurrency;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::{core_to_py, portfolio_to_py};

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::portfolio::container::PyPortfolio;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "PortfolioPrimitiveExposureReport")]
#[pyclass(
    name = "PortfolioPrimitiveExposureReport",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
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
    base_currency -> PyCurrency = PyCurrency::from_inner(s.inner.base_currency);
    path_count -> usize = s.inner.paths.len();
    aggregate_count -> usize = s.inner.aggregates.len();
});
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
#[pyo3(text_signature = "(portfolio, market, metrics)")]
fn primitive_exposures(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    metrics: Vec<String>,
) -> PyResult<PyPortfolioPrimitiveExposureReport> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let metrics = metrics
        .into_iter()
        .map(MetricId::try_from)
        .collect::<Result<Vec<_>, _>>()
        .map_err(core_to_py)?;
    py.detach(move || {
        finstack_quant_portfolio::primitive::primitive_exposures(portfolio, market, &metrics)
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
