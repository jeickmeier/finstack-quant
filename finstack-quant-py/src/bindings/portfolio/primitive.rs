//! Portfolio-wide primitive exposure look-through
//! (`finstack_quant_portfolio::primitive::primitive_exposures`).

use pyo3::prelude::*;

use finstack_quant_portfolio::primitive::PortfolioPrimitiveExposureReport;
use finstack_quant_valuations::metrics::MetricId;

use crate::bindings::core::currency::PyCurrency;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::tabular_methods;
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

#[pymethods]
impl PyPortfolioPrimitiveExposureReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "PortfolioPrimitiveExposureReport.base_currency")]
    #[getter]
    fn base_currency(&self) -> PyCurrency {
        PyCurrency::from_inner(self.inner.base_currency)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "PortfolioPrimitiveExposureReport.path_count")]
    #[getter]
    fn path_count(&self) -> usize {
        self.inner.paths.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "PortfolioPrimitiveExposureReport.aggregate_count")]
    #[getter]
    fn aggregate_count(&self) -> usize {
        self.inner.aggregates.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._primitive", "PortfolioPrimitiveExposureReport.to_paths_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_paths_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_paths_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "PortfolioPrimitiveExposureReport(base_currency={}, paths={}, aggregates={})",
            self.inner.base_currency,
            self.inner.paths.len(),
            self.inner.aggregates.len()
        )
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

crate::bindings::macros::wire_methods!(
    PyPortfolioPrimitiveExposureReport,
    PortfolioPrimitiveExposureReport,
    "PortfolioPrimitiveExposureReport",
    module = "finstack_quant.portfolio._primitive"
);
