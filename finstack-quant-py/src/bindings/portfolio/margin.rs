//! Portfolio margin aggregation: netting-set initial and variation margin.

use std::collections::HashMap;

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::margin::im::PySimmSensitivities;
use crate::bindings::margin::types::{PyImCollateralResult, PyImMethodology, PyNettingSetId};
use crate::errors::portfolio_to_py;
use finstack_quant_portfolio::{margin::NettingSetMargin, margin::PortfolioMarginResult};

use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::margin::PyFrtbSensitivities;
use crate::bindings::portfolio::container::PyPortfolio;
use finstack_quant_portfolio::frtb::{
    CsrQuoteClassification, CsrQuoteDelta, CsrQuoteSource, GirrQuoteDelta, GirrQuoteTarget,
    csr_quote_delta as csr_quote_delta_rs, girr_quote_delta as girr_quote_delta_rs,
};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "NettingSetMargin")]
#[pyclass(name = "NettingSetMargin", module = "finstack_quant.portfolio", frozen)]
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
py_getters!(PyNettingSetMargin("NettingSetMargin", module = "finstack_quant.portfolio._margin") |s| {
    netting_set_id -> PyNettingSetId = PyNettingSetId {
        inner: s.inner.netting_set_id.clone(),
    };
    csa_id -> Option<String> = s.inner.csa_id.clone();
    initial_margin -> PyMoney = PyMoney::from_inner(s.inner.initial_margin);
    variation_margin -> PyMoney = PyMoney::from_inner(s.inner.variation_margin);
    total_margin -> PyMoney = PyMoney::from_inner(s.inner.total_margin);
    position_count -> usize = s.inner.position_count;
    im_methodology -> PyImMethodology = PyImMethodology {
        inner: s.inner.im_methodology,
    };
    is_approximate -> bool = s.inner.is_approximate;
    sensitivities -> Option<PySimmSensitivities> = s
        .inner
        .sensitivities
        .clone()
        .map(|inner| PySimmSensitivities { inner });
    is_cleared -> bool = s.inner.is_cleared();
    is_partial -> bool = s.inner.is_partial();
    degraded_position_ids -> Vec<String> = s
        .inner
        .degraded_position_ids
        .iter()
        .map(|id| id.as_str().to_owned())
        .collect();
});
py_py_getters!(PyNettingSetMargin("NettingSetMargin", module = "finstack_quant.portfolio._margin") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    im_breakdown -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (risk_class, amount) in &s.inner.im_breakdown {
            out.set_item(risk_class, PyMoney::from_inner(*amount))?;
        }
        Ok(out)
    };
});

#[pymethods]
impl PyNettingSetMargin {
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
    frozen
)]
#[derive(Clone)]
pub struct PyPortfolioMarginResult {
    pub(crate) inner: PortfolioMarginResult,
}

plot_accessor!(
    PyPortfolioMarginResult,
    "PortfolioMarginResult",
    module = "finstack_quant.portfolio._margin"
);

wire_methods!(
    PyPortfolioMarginResult,
    PortfolioMarginResult,
    "PortfolioMarginResult",
    module = "finstack_quant.portfolio._margin"
);
py_getters!(PyPortfolioMarginResult("PortfolioMarginResult", module = "finstack_quant.portfolio._margin") |s| {
    base_currency -> String = s.inner.base_currency.to_string();
    total_initial_margin -> PyMoney = PyMoney::from_inner(s.inner.total_initial_margin);
    total_variation_margin -> PyMoney = PyMoney::from_inner(s.inner.total_variation_margin);
    total_margin -> PyMoney = PyMoney::from_inner(s.inner.total_margin);
    total_required_im_collateral -> PyMoney = PyMoney::from_inner(s.inner.total_required_im_collateral);
    total_im_transfer -> PyMoney = PyMoney::from_inner(s.inner.total_im_transfer);
    total_segregated_im -> PyMoney = PyMoney::from_inner(s.inner.total_segregated_im);
    total_positions -> usize = s.inner.total_positions;
    positions_without_margin -> usize = s.inner.positions_without_margin;
    degraded_positions -> Vec<(String, String)> = s
        .inner
        .degraded_positions
        .iter()
        .map(|(id, message)| (id.as_str().to_owned(), message.clone()))
        .collect();
    notes -> Vec<(String, String)> = s
        .inner
        .notes
        .iter()
        .map(|(id, message)| (id.as_str().to_owned(), message.clone()))
        .collect();
});
py_py_getters!(PyPortfolioMarginResult("PortfolioMarginResult", module = "finstack_quant.portfolio._margin") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    by_csa -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (csa_id, account) in &s.inner.by_csa {
            out.set_item(
                csa_id,
                PyImCollateralResult {
                    inner: account.clone(),
                },
            )?;
        }
        Ok(out)
    };
    by_netting_set -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for margin in s.inner.netting_sets_sorted() {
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
    };
});

#[pymethods]
impl PyPortfolioMarginResult {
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
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::margin::portfolio_margin(
                portfolio,
                market,
                as_of,
                &collateral,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioMarginResult { inner })
}

macro_rules! quote_delta_wrapper {
    ($py_type:ident, $rust_type:ty, $name:literal) => {
        #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", $name)]
        #[pyclass(
            name = $name,
            module = "finstack_quant.portfolio",
            frozen
        )]
        struct $py_type {
            inner: $rust_type,
        }

        serde_repr!($py_type, $name);

        wire_methods!(
            $py_type,
            $rust_type,
            $name,
            module = "finstack_quant.portfolio._margin"
        );

        py_getters!($py_type($name, module = "finstack_quant.portfolio._margin") |s| {
            portfolio_id -> String = s.inner.portfolio_id.clone();
            market_hash -> String = s.inner.market_hash.clone();
            pricing_hash -> String = s.inner.pricing_hash.clone();
            sensitivities -> PyFrtbSensitivities = PyFrtbSensitivities::from_inner(s.inner.sensitivities.clone());
        });

        py_py_getters!($py_type($name, module = "finstack_quant.portfolio._margin") |s, py, 'py| {
            as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
        });

        serde_getters!($py_type($name, module = "finstack_quant.portfolio._margin") |s| {
            quote_risk = &s.inner.quote_risk;
        });

        tabular_methods!(
            $py_type,
            $name,
            module = "finstack_quant.portfolio._margin",
            table = to_table
        );
    };
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "GirrQuoteTarget")]
#[pyclass(name = "GirrQuoteTarget", module = "finstack_quant.portfolio", frozen)]
struct PyGirrQuoteTarget {
    inner: GirrQuoteTarget,
}

serde_repr!(PyGirrQuoteTarget, "GirrQuoteTarget");

wire_methods!(
    PyGirrQuoteTarget,
    GirrQuoteTarget,
    "GirrQuoteTarget",
    module = "finstack_quant.portfolio._margin"
);

py_getters!(PyGirrQuoteTarget("GirrQuoteTarget", module = "finstack_quant.portfolio._margin") |s| {
    risk_currency -> String = s.inner.risk_currency.to_string();
    risk_curve_id -> String = s.inner.risk_curve_id.to_string();
    vertex -> String = s.inner.vertex.clone();
});

serde_getters!(
    PyGirrQuoteTarget(
        "GirrQuoteTarget",
        module = "finstack_quant.portfolio._margin"
    ) | s
        | {
            source = &s.inner.source;
            quote = &s.inner.quote;
        }
);

#[pymethods]
impl PyGirrQuoteTarget {
    #[new]
    #[pyo3(signature = (*, risk_currency, risk_curve_id, vertex, source, quote))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "GirrQuoteTarget.__init__")]
    fn new(
        py: Python<'_>,
        risk_currency: &Bound<'_, PyAny>,
        risk_curve_id: &str,
        vertex: String,
        source: &Bound<'_, PyAny>,
        quote: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: GirrQuoteTarget {
                risk_currency: extract_currency(risk_currency)?,
                risk_curve_id: risk_curve_id.into(),
                vertex,
                source: py_to_serde(py, source, "GIRR quote source")?,
                quote: py_to_serde(py, quote, "GIRR quote coordinate")?,
            },
        })
    }
}

quote_delta_wrapper!(PyGirrQuoteDelta, GirrQuoteDelta, "GirrQuoteDelta");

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
    let inner = py
        .detach(|| girr_quote_delta_rs(portfolio, market, &pricing.inner, &targets))
        .map_err(portfolio_to_py)?;
    Ok(PyGirrQuoteDelta { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteClassification")]
#[pyclass(
    name = "CsrQuoteClassification",
    module = "finstack_quant.portfolio",
    frozen
)]
struct PyCsrQuoteClassification {
    inner: CsrQuoteClassification,
}

serde_repr!(PyCsrQuoteClassification, "CsrQuoteClassification");

wire_methods!(
    PyCsrQuoteClassification,
    CsrQuoteClassification,
    "CsrQuoteClassification",
    module = "finstack_quant.portfolio._margin"
);

py_getters!(PyCsrQuoteClassification("CsrQuoteClassification", module = "finstack_quant.portfolio._margin") |s| {
    issuer -> String = s.inner.issuer.clone();
    currency -> String = s.inner.currency.to_string();
    seniority -> String = s.inner.seniority.to_string();
    bucket -> u8 = s.inner.bucket;
    source_id -> String = s.inner.source_id.clone();
});

py_py_getters!(PyCsrQuoteClassification("CsrQuoteClassification", module = "finstack_quant.portfolio._margin") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
});

#[pymethods]
impl PyCsrQuoteClassification {
    #[new]
    #[pyo3(signature = (*, issuer, currency, seniority, bucket, source_id, as_of))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteClassification.__init__")]
    fn new(
        issuer: String,
        currency: &Bound<'_, PyAny>,
        seniority: &str,
        bucket: u8,
        source_id: String,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: CsrQuoteClassification {
                issuer,
                currency: extract_currency(currency)?,
                seniority: seniority.parse().map_err(crate::errors::core_to_py)?,
                bucket,
                source_id,
                as_of: py_to_date(as_of)?,
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "CsrQuoteSource")]
#[pyclass(name = "CsrQuoteSource", module = "finstack_quant.portfolio", frozen)]
struct PyCsrQuoteSource {
    inner: CsrQuoteSource,
}

serde_repr!(PyCsrQuoteSource, "CsrQuoteSource");

wire_methods!(
    PyCsrQuoteSource,
    CsrQuoteSource,
    "CsrQuoteSource",
    module = "finstack_quant.portfolio._margin"
);

py_getters!(PyCsrQuoteSource("CsrQuoteSource", module = "finstack_quant.portfolio._margin") |s| {
    curve_id -> String = s.inner.curve_id.to_string();
    classification -> PyCsrQuoteClassification = PyCsrQuoteClassification {
        inner: s.inner.classification.clone(),
    };
});

serde_getters!(
    PyCsrQuoteSource(
        "CsrQuoteSource",
        module = "finstack_quant.portfolio._margin"
    ) | s
        | {
            vertices = &s.inner.vertices;
        }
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

quote_delta_wrapper!(PyCsrQuoteDelta, CsrQuoteDelta, "CsrQuoteDelta");

py_getters!(PyCsrQuoteDelta("CsrQuoteDelta", module = "finstack_quant.portfolio._margin") |s| {
    sources -> Vec<PyCsrQuoteSource> = s
        .inner
        .sources
        .iter()
        .cloned()
        .map(|inner| PyCsrQuoteSource { inner })
        .collect();
});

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
    let inner = py
        .detach(|| csr_quote_delta_rs(portfolio, market, &pricing.inner, &sources))
        .map_err(portfolio_to_py)?;
    Ok(PyCsrQuoteDelta { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._margin", "PortfolioFrtbConfig")]
#[pyclass(
    name = "PortfolioFrtbConfig",
    module = "finstack_quant.portfolio",
    frozen
)]
struct PyPortfolioFrtbConfig {
    inner: finstack_quant_portfolio::frtb::PortfolioFrtbConfig,
}

serde_repr!(PyPortfolioFrtbConfig, "PortfolioFrtbConfig");

wire_methods!(
    PyPortfolioFrtbConfig,
    finstack_quant_portfolio::frtb::PortfolioFrtbConfig,
    "PortfolioFrtbConfig",
    module = "finstack_quant.portfolio._margin"
);

py_getters!(PyPortfolioFrtbConfig("PortfolioFrtbConfig", module = "finstack_quant.portfolio._margin") |s| {
    girr_targets -> Vec<PyGirrQuoteTarget> = s
        .inner
        .girr_targets
        .iter()
        .cloned()
        .map(|inner| PyGirrQuoteTarget { inner })
        .collect();
    csr_sources -> Vec<PyCsrQuoteSource> = s
        .inner
        .csr_sources
        .iter()
        .cloned()
        .map(|inner| PyCsrQuoteSource { inner })
        .collect();
});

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
            inner: finstack_quant_portfolio::frtb::PortfolioFrtbConfig {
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
    frozen
)]
struct PyPortfolioFrtbSensitivitiesResult {
    inner: finstack_quant_portfolio::frtb::PortfolioFrtbSensitivitiesResult,
}

serde_repr!(
    PyPortfolioFrtbSensitivitiesResult,
    "PortfolioFrtbSensitivitiesResult"
);

wire_methods!(
    PyPortfolioFrtbSensitivitiesResult,
    finstack_quant_portfolio::frtb::PortfolioFrtbSensitivitiesResult,
    "PortfolioFrtbSensitivitiesResult",
    module = "finstack_quant.portfolio._margin"
);

py_getters!(PyPortfolioFrtbSensitivitiesResult("PortfolioFrtbSensitivitiesResult", module = "finstack_quant.portfolio._margin") |s| {
    sensitivities -> PyFrtbSensitivities = PyFrtbSensitivities::from_inner(s.inner.sensitivities.clone());
    positions_mapped -> usize = s.inner.positions_mapped;
    girr -> PyGirrQuoteDelta = PyGirrQuoteDelta { inner: s.inner.girr.clone() };
    csr -> PyCsrQuoteDelta = PyCsrQuoteDelta { inner: s.inner.csr.clone() };
});
serde_getters!(
    PyPortfolioFrtbSensitivitiesResult(
        "PortfolioFrtbSensitivitiesResult",
        module = "finstack_quant.portfolio._margin"
    ) | s
        | {
            positions_unmapped = &s.inner.positions_unmapped;
        }
);

tabular_methods!(
    PyPortfolioFrtbSensitivitiesResult,
    "PortfolioFrtbSensitivitiesResult",
    module = "finstack_quant.portfolio._margin",
    table = to_table
);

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
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::frtb::portfolio_frtb_sensitivities(
                portfolio,
                market,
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
