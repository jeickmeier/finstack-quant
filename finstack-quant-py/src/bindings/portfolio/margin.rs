//! Portfolio margin aggregation: netting-set initial and variation margin.

use std::collections::HashMap;

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::margin::im::PySimmSensitivities;
use crate::bindings::margin::types::{PyImCollateralResult, PyImMethodology, PyNettingSetId};
use crate::errors::portfolio_to_py;
use finstack_quant_portfolio::{margin::NettingSetMargin, margin::PortfolioMarginResult};

use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::margin::PyFrtbSensitivities;
use crate::bindings::module_utils::{parse_currency, py_to_serde};
use crate::bindings::portfolio::container::PyPortfolio;
use finstack_quant_portfolio::margin::{
    CsrQuoteClassification, CsrQuoteDelta, CsrQuoteSource, GirrQuoteDelta, GirrQuoteTarget,
    csr_quote_delta as csr_quote_delta_rs, girr_quote_delta as girr_quote_delta_rs,
};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin")]
#[pyclass(
    name = "NettingSetMargin",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyNettingSetMargin {
    pub(crate) inner: NettingSetMargin,
}

wire_methods!(
    PyNettingSetMargin,
    NettingSetMargin,
    "NettingSetMargin",
    module = "finstack_quant.portfolio._margin"
);

#[pymethods]
impl PyNettingSetMargin {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.netting_set_id")]
    #[getter]
    fn netting_set_id(&self) -> PyNettingSetId {
        PyNettingSetId {
            inner: self.inner.netting_set_id.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.csa_id")]
    #[getter]
    fn csa_id(&self) -> Option<String> {
        self.inner.csa_id.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.initial_margin")]
    #[getter]
    fn initial_margin(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.initial_margin)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.variation_margin")]
    #[getter]
    fn variation_margin(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.variation_margin)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.total_margin")]
    #[getter]
    fn total_margin(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_margin)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.position_count")]
    #[getter]
    fn position_count(&self) -> usize {
        self.inner.position_count
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.im_methodology")]
    #[getter]
    fn im_methodology(&self) -> PyImMethodology {
        PyImMethodology {
            inner: self.inner.im_methodology,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.is_approximate")]
    #[getter]
    fn is_approximate(&self) -> bool {
        self.inner.is_approximate
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.sensitivities")]
    #[getter]
    fn sensitivities(&self) -> Option<PySimmSensitivities> {
        self.inner
            .sensitivities
            .clone()
            .map(|inner| PySimmSensitivities { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.im_breakdown")]
    #[getter]
    fn im_breakdown<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let mut entries: Vec<_> = self.inner.im_breakdown.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        let out = PyDict::new(py);
        for (risk_class, amount) in entries {
            out.set_item(risk_class, PyMoney::from_inner(*amount))?;
        }
        Ok(out)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin.is_cleared")]
    #[getter]
    fn is_cleared(&self) -> bool {
        self.inner.is_cleared()
    }

    fn __repr__(&self) -> String {
        format!(
            "NettingSetMargin(netting_set_id={:?}, initial_margin={} {ccy}, variation_margin={} {ccy}, positions={})",
            self.inner.netting_set_id.to_string(),
            self.inner.initial_margin.amount(),
            self.inner.variation_margin.amount(),
            self.inner.position_count,
            ccy = self.inner.initial_margin.currency(),
        )
    }
}

impl PyNettingSetMargin {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyNettingSetMargin,
    "NettingSetMargin",
    module = "finstack_quant.portfolio._margin"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult")]
#[pyclass(
    name = "PortfolioMarginResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPortfolioMarginResult {
    pub(crate) inner: PortfolioMarginResult,
}

wire_methods!(
    PyPortfolioMarginResult,
    PortfolioMarginResult,
    "PortfolioMarginResult",
    module = "finstack_quant.portfolio._margin"
);

#[pymethods]
impl PyPortfolioMarginResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.base_currency")]
    #[getter]
    fn base_currency(&self) -> String {
        self.inner.base_currency.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.total_initial_margin")]
    #[getter]
    fn total_initial_margin(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_initial_margin)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.total_variation_margin")]
    #[getter]
    fn total_variation_margin(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_variation_margin)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.total_margin")]
    #[getter]
    fn total_margin(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_margin)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.by_csa")]
    #[getter]
    fn by_csa<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let mut entries: Vec<_> = self.inner.by_csa.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        let out = PyDict::new(py);
        for (csa_id, account) in entries {
            out.set_item(
                csa_id,
                PyImCollateralResult {
                    inner: account.clone(),
                },
            )?;
        }
        Ok(out)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.total_required_im_collateral")]
    #[getter]
    fn total_required_im_collateral(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_required_im_collateral)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.total_im_transfer")]
    #[getter]
    fn total_im_transfer(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_im_transfer)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.total_segregated_im")]
    #[getter]
    fn total_segregated_im(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_segregated_im)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.by_netting_set")]
    #[getter]
    fn by_netting_set<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for margin in self.inner.netting_sets_sorted() {
            out.set_item(
                PyNettingSetId {
                    inner: margin.netting_set_id.clone(),
                },
                PyNettingSetMargin {
                    inner: margin.clone(),
                },
            )?;
        }
        Ok(out)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.total_positions")]
    #[getter]
    fn total_positions(&self) -> usize {
        self.inner.total_positions
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.positions_without_margin")]
    #[getter]
    fn positions_without_margin(&self) -> usize {
        self.inner.positions_without_margin
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioMarginResult.degraded_positions")]
    #[getter]
    fn degraded_positions(&self) -> Vec<(String, String)> {
        self.inner
            .degraded_positions
            .iter()
            .map(|(id, message)| (id.as_str().to_owned(), message.clone()))
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "PortfolioMarginResult(as_of={}, total_initial_margin={} {ccy}, total_variation_margin={} {ccy}, netting_sets={}, degraded={})",
            self.inner.as_of,
            self.inner.total_initial_margin.amount(),
            self.inner.total_variation_margin.amount(),
            self.inner.by_netting_set.len(),
            self.inner.degraded_positions.len(),
            ccy = self.inner.base_currency,
        )
    }
}

impl PyPortfolioMarginResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPortfolioMarginResult,
    "PortfolioMarginResult",
    module = "finstack_quant.portfolio._margin"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "portfolio_margin")]
#[pyfunction]
#[pyo3(signature = (portfolio, market, as_of, current_im_collateral=None))]
#[pyo3(text_signature = "(portfolio, market, as_of, current_im_collateral=None)")]
fn portfolio_margin(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    current_im_collateral: Option<HashMap<String, PyMoney>>,
) -> PyResult<PyPortfolioMarginResult> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let as_of = py_to_date(as_of)?;
    let collateral: finstack_quant_core::FxHashMap<String, finstack_quant_core::money::Money> =
        current_im_collateral
            .unwrap_or_default()
            .into_iter()
            .map(|(csa_id, money)| (csa_id, money.inner))
            .collect();
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::margin::portfolio_margin(
                portfolio_ref,
                market_ref,
                as_of,
                &collateral,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioMarginResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "GirrQuoteTarget")]
#[pyclass(
    name = "GirrQuoteTarget",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyGirrQuoteTarget {
    inner: GirrQuoteTarget,
}

crate::bindings::macros::serde_repr!(PyGirrQuoteTarget, "GirrQuoteTarget");

wire_methods!(
    PyGirrQuoteTarget,
    GirrQuoteTarget,
    "GirrQuoteTarget",
    module = "finstack_quant.portfolio._margin",
    to_dict
);

#[pymethods]
impl PyGirrQuoteTarget {
    #[new]
    #[pyo3(signature = (*, risk_currency, risk_curve_id, vertex, source, quote))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "GirrQuoteTarget.__init__")]
    fn new(
        py: Python<'_>,
        risk_currency: &str,
        risk_curve_id: &str,
        vertex: String,
        source: &Bound<'_, PyAny>,
        quote: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: GirrQuoteTarget {
                risk_currency: parse_currency(risk_currency)?,
                risk_curve_id: risk_curve_id.into(),
                vertex,
                source: py_to_serde(py, source, "GIRR quote source")?,
                quote: py_to_serde(py, quote, "GIRR quote coordinate")?,
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "GirrQuoteDelta")]
#[pyclass(
    name = "GirrQuoteDelta",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyGirrQuoteDelta {
    inner: GirrQuoteDelta,
}

crate::bindings::macros::serde_repr!(PyGirrQuoteDelta, "GirrQuoteDelta");

wire_methods!(
    PyGirrQuoteDelta,
    GirrQuoteDelta,
    "GirrQuoteDelta",
    module = "finstack_quant.portfolio._margin",
    to_dict
);

py_getters!(PyGirrQuoteDelta |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "GirrQuoteDelta.sensitivities")]
    sensitivities -> PyFrtbSensitivities = PyFrtbSensitivities::from_inner(s.inner.sensitivities.clone());
});

#[pymethods]
impl PyGirrQuoteDelta {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "GirrQuoteDelta.as_of")]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }
}

#[pyfunction]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "girr_quote_delta")]
fn girr_quote_delta(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    pricing: &PyFinstackConfig,
    targets: Vec<Py<PyGirrQuoteTarget>>,
) -> PyResult<PyGirrQuoteDelta> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let targets = targets
        .into_iter()
        .map(|target| target.borrow(py).inner.clone())
        .collect::<Vec<_>>();
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let inner = py
        .detach(|| girr_quote_delta_rs(portfolio_ref, market_ref, &pricing.inner, &targets))
        .map_err(portfolio_to_py)?;
    Ok(PyGirrQuoteDelta { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteClassification")]
#[pyclass(
    name = "CsrQuoteClassification",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyCsrQuoteClassification {
    inner: CsrQuoteClassification,
}

crate::bindings::macros::serde_repr!(PyCsrQuoteClassification, "CsrQuoteClassification");

wire_methods!(
    PyCsrQuoteClassification,
    CsrQuoteClassification,
    "CsrQuoteClassification",
    module = "finstack_quant.portfolio._margin"
);

#[pymethods]
impl PyCsrQuoteClassification {
    #[new]
    #[pyo3(signature = (*, issuer, currency, seniority, bucket, source_id, as_of))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteClassification.__init__")]
    fn new(
        issuer: String,
        currency: &str,
        seniority: &str,
        bucket: u8,
        source_id: String,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: CsrQuoteClassification {
                issuer,
                currency: parse_currency(currency)?,
                seniority: seniority.parse().map_err(crate::errors::core_to_py)?,
                bucket,
                source_id,
                as_of: crate::bindings::date_utils::py_to_date(as_of)?,
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteSource")]
#[pyclass(
    name = "CsrQuoteSource",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyCsrQuoteSource {
    inner: CsrQuoteSource,
}

crate::bindings::macros::serde_repr!(PyCsrQuoteSource, "CsrQuoteSource");

wire_methods!(
    PyCsrQuoteSource,
    CsrQuoteSource,
    "CsrQuoteSource",
    module = "finstack_quant.portfolio._margin",
    to_dict
);

#[pymethods]
impl PyCsrQuoteSource {
    #[new]
    #[pyo3(signature = (*, curve_id, classification, vertices))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteSource.__init__")]
    fn new(
        py: Python<'_>,
        curve_id: &str,
        classification: PyRef<'_, PyCsrQuoteClassification>,
        vertices: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: CsrQuoteSource {
                curve_id: curve_id.into(),
                classification: classification.inner.clone(),
                vertices: py_to_serde(py, vertices, "CSR quote coordinates")?,
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteDelta")]
#[pyclass(
    name = "CsrQuoteDelta",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyCsrQuoteDelta {
    inner: CsrQuoteDelta,
}

crate::bindings::macros::serde_repr!(PyCsrQuoteDelta, "CsrQuoteDelta");

wire_methods!(
    PyCsrQuoteDelta,
    CsrQuoteDelta,
    "CsrQuoteDelta",
    module = "finstack_quant.portfolio._margin",
    to_dict
);

py_getters!(PyCsrQuoteDelta |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteDelta.sensitivities")]
    sensitivities -> PyFrtbSensitivities = PyFrtbSensitivities::from_inner(s.inner.sensitivities.clone());
});

#[pymethods]
impl PyCsrQuoteDelta {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteDelta.as_of")]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }
}

#[pyfunction]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "csr_quote_delta")]
fn csr_quote_delta(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    pricing: &PyFinstackConfig,
    sources: Vec<Py<PyCsrQuoteSource>>,
) -> PyResult<PyCsrQuoteDelta> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let sources = sources
        .into_iter()
        .map(|source| source.borrow(py).inner.clone())
        .collect::<Vec<_>>();
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let inner = py
        .detach(|| csr_quote_delta_rs(portfolio_ref, market_ref, &pricing.inner, &sources))
        .map_err(portfolio_to_py)?;
    Ok(PyCsrQuoteDelta { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbConfig")]
#[pyclass(
    name = "PortfolioFrtbConfig",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyPortfolioFrtbConfig {
    inner: finstack_quant_portfolio::margin::PortfolioFrtbConfig,
}

crate::bindings::macros::serde_repr!(PyPortfolioFrtbConfig, "PortfolioFrtbConfig");

wire_methods!(
    PyPortfolioFrtbConfig,
    finstack_quant_portfolio::margin::PortfolioFrtbConfig,
    "PortfolioFrtbConfig",
    module = "finstack_quant.portfolio._margin"
);

#[pymethods]
impl PyPortfolioFrtbConfig {
    #[new]
    #[pyo3(signature = (*, girr_targets, csr_sources))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbConfig.__init__")]
    fn new(
        py: Python<'_>,
        girr_targets: Vec<Py<PyGirrQuoteTarget>>,
        csr_sources: Vec<Py<PyCsrQuoteSource>>,
    ) -> Self {
        Self {
            inner: finstack_quant_portfolio::margin::PortfolioFrtbConfig {
                girr_targets: girr_targets
                    .iter()
                    .map(|target| target.borrow(py).inner.clone())
                    .collect(),
                csr_sources: csr_sources
                    .iter()
                    .map(|source| source.borrow(py).inner.clone())
                    .collect(),
            },
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbSensitivitiesResult")]
#[pyclass(
    name = "PortfolioFrtbSensitivitiesResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyPortfolioFrtbSensitivitiesResult {
    inner: finstack_quant_portfolio::margin::PortfolioFrtbSensitivitiesResult,
}

crate::bindings::macros::serde_repr!(
    PyPortfolioFrtbSensitivitiesResult,
    "PortfolioFrtbSensitivitiesResult"
);

wire_methods!(
    PyPortfolioFrtbSensitivitiesResult,
    finstack_quant_portfolio::margin::PortfolioFrtbSensitivitiesResult,
    "PortfolioFrtbSensitivitiesResult",
    module = "finstack_quant.portfolio._margin"
);

py_getters!(PyPortfolioFrtbSensitivitiesResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbSensitivitiesResult.sensitivities")]
    sensitivities -> PyFrtbSensitivities = PyFrtbSensitivities::from_inner(s.inner.sensitivities.clone());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbSensitivitiesResult.positions_mapped")]
    positions_mapped -> usize = s.inner.positions_mapped;
});

#[pymethods]
impl PyPortfolioFrtbSensitivitiesResult {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbSensitivitiesResult.girr")]
    fn girr(&self) -> PyGirrQuoteDelta {
        PyGirrQuoteDelta {
            inner: self.inner.girr.clone(),
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbSensitivitiesResult.csr")]
    fn csr(&self) -> PyCsrQuoteDelta {
        PyCsrQuoteDelta {
            inner: self.inner.csr.clone(),
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbSensitivitiesResult.positions_unmapped")]
    fn positions_unmapped<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.positions_unmapped)
    }
}

#[pyfunction]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "portfolio_frtb_sensitivities")]
fn portfolio_frtb_sensitivities(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    pricing: &PyFinstackConfig,
    config: &PyPortfolioFrtbConfig,
) -> PyResult<PyPortfolioFrtbSensitivitiesResult> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::margin::portfolio_frtb_sensitivities(
                portfolio_ref,
                market_ref,
                &pricing.inner,
                &config.inner,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioFrtbSensitivitiesResult { inner })
}

pub(super) fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolioFrtbConfig>()?;
    m.add_class::<PyPortfolioFrtbSensitivitiesResult>()?;
    m.add_function(wrap_pyfunction!(portfolio_frtb_sensitivities, m)?)?;
    m.add_class::<PyCsrQuoteClassification>()?;
    m.add_class::<PyCsrQuoteSource>()?;
    m.add_class::<PyCsrQuoteDelta>()?;
    m.add_function(wrap_pyfunction!(csr_quote_delta, m)?)?;
    m.add_class::<PyGirrQuoteTarget>()?;
    m.add_class::<PyGirrQuoteDelta>()?;
    m.add_function(wrap_pyfunction!(girr_quote_delta, m)?)?;
    m.add_class::<PyNettingSetMargin>()?;
    m.add_class::<PyPortfolioMarginResult>()?;
    m.add_function(wrap_pyfunction!(portfolio_margin, m)?)?;
    Ok(())
}
