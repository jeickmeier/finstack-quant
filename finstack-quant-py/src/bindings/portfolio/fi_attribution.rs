//! Python bindings for Campisi fixed-income benchmark attribution.
//!
//! The entry points return `Py*` wrappers over the canonical Rust results;
//! each wrapper's `to_json()` gives the exact JSON wire string (same pattern as
//! the Brinson bindings in [`super::brinson`]).

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule};

use crate::bindings::core::money::{PyMoney, decimal_to_py};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::portfolio::attribution::PyReconciliationReport;
use crate::errors::{core_to_py, portfolio_to_py};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiAttributionResult")]
#[pyclass(
    name = "FiAttributionResult",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub struct PyFiAttributionResult {
    pub(crate) inner: finstack_quant_portfolio::fi_attribution::FiAttributionResult,
}

wire_methods!(
    PyFiAttributionResult,
    finstack_quant_portfolio::fi_attribution::FiAttributionResult,
    "FiAttributionResult",
    module = "finstack_quant.portfolio._fi_attribution"
);
py_getters!(PyFiAttributionResult("FiAttributionResult", module = "finstack_quant.portfolio._fi_attribution") |s| {
    portfolio_return -> f64 = s.inner.portfolio_return;
    benchmark_return -> f64 = s.inner.benchmark_return;
    active_return -> f64 = s.inner.active_return;
    total_allocation -> f64 = s.inner.total_allocation;
    total_active_carry -> f64 = s.inner.total_active_carry;
    total_active_treasury -> f64 = s.inner.total_active_treasury;
    total_active_spread -> f64 = s.inner.total_active_spread;
    total_residual -> f64 = s.inner.total_residual;
});
serde_getters!(
    PyFiAttributionResult(
        "FiAttributionResult",
        module = "finstack_quant.portfolio._fi_attribution"
    ) | s
        | {
            sectors = &s.inner.sectors;
            portfolio_components = &s.inner.portfolio_components;
            benchmark_components = &s.inner.benchmark_components;
        }
);
serde_repr!(PyFiAttributionResult, "FiAttributionResult");

#[pymethods]
impl PyFiAttributionResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiAttributionResult.reconciliation_check")]
    #[pyo3(text_signature = "($self, tolerance)")]
    fn reconciliation_check(&self, tolerance: f64) -> PyResult<PyReconciliationReport> {
        self.inner
            .reconciliation_check(tolerance)
            .map(|inner| PyReconciliationReport { inner })
            .map_err(portfolio_to_py)
    }
}

impl PyFiAttributionResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyFiAttributionResult,
    "FiAttributionResult",
    module = "finstack_quant.portfolio._fi_attribution"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiCarinoLinkedResult")]
#[pyclass(
    name = "FiCarinoLinkedResult",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub struct PyFiCarinoLinkedResult {
    pub(crate) inner: finstack_quant_portfolio::fi_attribution::FiCarinoLinkedResult,
}

wire_methods!(
    PyFiCarinoLinkedResult,
    finstack_quant_portfolio::fi_attribution::FiCarinoLinkedResult,
    "FiCarinoLinkedResult",
    module = "finstack_quant.portfolio._fi_attribution"
);
py_getters!(PyFiCarinoLinkedResult("FiCarinoLinkedResult", module = "finstack_quant.portfolio._fi_attribution") |s| {
    portfolio_return_compounded -> f64 = s.inner.portfolio_return_compounded;
    benchmark_return_compounded -> f64 = s.inner.benchmark_return_compounded;
    active_return_compounded -> f64 = s.inner.active_return_compounded;
    linked_allocation -> f64 = s.inner.linked_allocation;
    linked_active_carry -> f64 = s.inner.linked_active_carry;
    linked_active_treasury -> f64 = s.inner.linked_active_treasury;
    linked_active_spread -> f64 = s.inner.linked_active_spread;
    linked_residual -> f64 = s.inner.linked_residual;
});
serde_getters!(
    PyFiCarinoLinkedResult(
        "FiCarinoLinkedResult",
        module = "finstack_quant.portfolio._fi_attribution"
    ) | s
        | {
            periods = &s.inner.periods;
            linked_sectors = &s.inner.linked_sectors;
        }
);
serde_repr!(PyFiCarinoLinkedResult, "FiCarinoLinkedResult");

impl PyFiCarinoLinkedResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyFiCarinoLinkedResult,
    "FiCarinoLinkedResult",
    module = "finstack_quant.portfolio._fi_attribution"
);

use finstack_quant_portfolio::fi_attribution::{
    FiAttributionConfig, FiPositionSnapshot, FiQuote, FiQuoteLeg, FiReportingBasis,
};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiQuote")]
#[pyclass(name = "FiQuote", module = "finstack_quant.portfolio", frozen)]
struct PyFiQuote {
    inner: FiQuote,
}

crate::bindings::macros::serde_repr!(PyFiQuote, "FiQuote");

wire_methods!(
    PyFiQuote,
    FiQuote,
    "FiQuote",
    module = "finstack_quant.portfolio._fi_attribution"
);

py_getters!(PyFiQuote("FiQuote", module = "finstack_quant.portfolio._fi_attribution") |s| {
    basis -> String = s.inner.basis.clone();
    rate -> f64 = s.inner.rate;
});

#[pymethods]
impl PyFiQuote {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiQuote.__init__")]
    #[new]
    fn new(basis: String, rate: f64) -> Self {
        Self {
            inner: FiQuote { basis, rate },
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiQuoteLeg")]
#[pyclass(name = "FiQuoteLeg", module = "finstack_quant.portfolio", frozen)]
struct PyFiQuoteLeg {
    inner: FiQuoteLeg,
}

crate::bindings::macros::serde_repr!(PyFiQuoteLeg, "FiQuoteLeg");

wire_methods!(
    PyFiQuoteLeg,
    FiQuoteLeg,
    "FiQuoteLeg",
    module = "finstack_quant.portfolio._fi_attribution"
);

py_getters!(PyFiQuoteLeg("FiQuoteLeg", module = "finstack_quant.portfolio._fi_attribution") |s| {
    sensitivity_basis -> String = s.inner.sensitivity_basis.clone();
    duration -> f64 = s.inner.duration;
    opening -> PyFiQuote = PyFiQuote {
        inner: s.inner.opening.clone(),
    };
    closing -> PyFiQuote = PyFiQuote {
        inner: s.inner.closing.clone(),
    };
});

#[pymethods]
impl PyFiQuoteLeg {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiQuoteLeg.__init__")]
    #[new]
    fn new(
        sensitivity_basis: String,
        duration: f64,
        opening: &PyFiQuote,
        closing: &PyFiQuote,
    ) -> Self {
        Self {
            inner: FiQuoteLeg {
                sensitivity_basis,
                duration,
                opening: opening.inner.clone(),
                closing: closing.inner.clone(),
            },
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiReportingBasis")]
#[pyclass(name = "FiReportingBasis", module = "finstack_quant.portfolio", frozen)]
struct PyFiReportingBasis {
    inner: FiReportingBasis,
}

crate::bindings::macros::serde_repr!(PyFiReportingBasis, "FiReportingBasis");

wire_methods!(
    PyFiReportingBasis,
    FiReportingBasis,
    "FiReportingBasis",
    module = "finstack_quant.portfolio._fi_attribution"
);

py_getters!(PyFiReportingBasis("FiReportingBasis", module = "finstack_quant.portfolio._fi_attribution") |s| {
    portfolio_series_id -> String = s.inner.portfolio_series_id.clone();
    benchmark_series_id -> String = s.inner.benchmark_series_id.clone();
    return_policy -> String = s.inner.return_policy.clone();
    valuation -> String = s.inner.valuation.clone();
    fx -> String = s.inner.fx.clone();
    fees -> String = s.inner.fees.clone();
});

#[pymethods]
impl PyFiReportingBasis {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiReportingBasis.__init__")]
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
            inner: FiReportingBasis {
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

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiAttributionConfig")]
#[pyclass(
    name = "FiAttributionConfig",
    module = "finstack_quant.portfolio",
    frozen
)]
struct PyFiAttributionConfig {
    inner: FiAttributionConfig,
}

crate::bindings::macros::serde_repr!(PyFiAttributionConfig, "FiAttributionConfig");

wire_methods!(
    PyFiAttributionConfig,
    FiAttributionConfig,
    "FiAttributionConfig",
    module = "finstack_quant.portfolio._fi_attribution"
);

py_getters!(PyFiAttributionConfig("FiAttributionConfig", module = "finstack_quant.portfolio._fi_attribution") |s| {
    currency -> String = s.inner.currency.to_string();
    basis -> PyFiReportingBasis = PyFiReportingBasis {
        inner: s.inner.basis.clone(),
    };
    sectors -> Vec<String> = s.inner.sectors.clone();
});

py_py_getters!(PyFiAttributionConfig("FiAttributionConfig", module = "finstack_quant.portfolio._fi_attribution") |s, py, 'py| {
    start -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start);
    end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.end);
});

#[pymethods]
impl PyFiAttributionConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiAttributionConfig.__init__")]
    #[new]
    fn new(
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
        basis: &PyFiReportingBasis,
        sectors: Vec<String>,
    ) -> PyResult<Self> {
        let start = crate::bindings::date_utils::py_to_date(start)?;
        let end = crate::bindings::date_utils::py_to_date(end)?;
        let currency = crate::bindings::core::currency::extract_currency(currency)?;
        Ok(Self {
            inner: FiAttributionConfig {
                start,
                end,
                currency,
                basis: basis.inner.clone(),
                sectors,
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiPositionSnapshot")]
#[pyclass(
    name = "FiPositionSnapshot",
    module = "finstack_quant.portfolio",
    frozen
)]
struct PyFiPositionSnapshot {
    inner: FiPositionSnapshot,
}

crate::bindings::macros::serde_repr!(PyFiPositionSnapshot, "FiPositionSnapshot");

wire_methods!(
    PyFiPositionSnapshot,
    FiPositionSnapshot,
    "FiPositionSnapshot",
    module = "finstack_quant.portfolio._fi_attribution"
);

py_getters!(PyFiPositionSnapshot("FiPositionSnapshot", module = "finstack_quant.portfolio._fi_attribution") |s| {
    id -> String = s.inner.id.clone();
    sector -> String = s.inner.sector.clone();
    total_return -> f64 = s.inner.total_return;
    opening_market_value -> PyMoney = PyMoney::from_inner(s.inner.opening_market_value);
    annual_coupon -> PyMoney = PyMoney::from_inner(s.inner.annual_coupon);
    treasury -> Option<PyFiQuoteLeg> = s
        .inner
        .treasury
        .clone()
        .map(|inner| PyFiQuoteLeg { inner });
    spread -> Option<PyFiQuoteLeg> = s
        .inner
        .spread
        .clone()
        .map(|inner| PyFiQuoteLeg { inner });
});

py_py_getters!(PyFiPositionSnapshot("FiPositionSnapshot", module = "finstack_quant.portfolio._fi_attribution") |s, py, 'py| {
    weight -> PyResult<Bound<'py, PyAny>> = decimal_to_py(py, s.inner.weight.0);
});

#[pymethods]
impl PyFiPositionSnapshot {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiPositionSnapshot.__init__")]
    #[new]
    fn new(
        id: String,
        sector: String,
        weight: &Bound<'_, PyAny>,
        total_return: f64,
        opening_market_value: &crate::bindings::core::money::PyMoney,
        annual_coupon: &crate::bindings::core::money::PyMoney,
    ) -> PyResult<Self> {
        let weight = crate::bindings::core::money::extract_exact_decimal(
            weight,
            "weight must be int, decimal string or decimal.Decimal",
        )?;
        Ok(Self {
            inner: FiPositionSnapshot {
                id,
                sector,
                weight: finstack_quant_core::wire::DecimalWire(weight),
                total_return,
                opening_market_value: opening_market_value.inner,
                annual_coupon: annual_coupon.inner,
                treasury: None,
                spread: None,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "FiPositionSnapshot.with_quote_legs")]
    #[pyo3(signature = (*, treasury=None, spread=None))]
    fn with_quote_legs(
        &self,
        treasury: Option<&PyFiQuoteLeg>,
        spread: Option<&PyFiQuoteLeg>,
    ) -> Self {
        Self {
            inner: FiPositionSnapshot {
                treasury: treasury.map(|leg| leg.inner.clone()),
                spread: spread.map(|leg| leg.inner.clone()),
                ..self.inner.clone()
            },
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "campisi_attribution")]
#[pyfunction]
fn campisi_attribution(
    py: Python<'_>,
    portfolio: Vec<Py<PyFiPositionSnapshot>>,
    benchmark: Vec<Py<PyFiPositionSnapshot>>,
    config: &PyFiAttributionConfig,
) -> PyResult<PyFiAttributionResult> {
    let snapshots = |side: Vec<Py<PyFiPositionSnapshot>>| {
        side.into_iter()
            .map(|position| position.get().inner.clone())
            .collect::<Vec<_>>()
    };
    let portfolio = snapshots(portfolio);
    let benchmark = snapshots(benchmark);
    let config = &config.inner;
    py.detach(|| {
        finstack_quant_portfolio::fi_attribution::campisi_attribution(
            &portfolio, &benchmark, config,
        )
    })
    .map(|inner| PyFiAttributionResult { inner })
    .map_err(portfolio_to_py)
}

#[pyfunction]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._fi_attribution", "campisi_carino_link")]
fn campisi_carino_link(
    py: Python<'_>,
    periods: Vec<Py<PyFiAttributionResult>>,
) -> PyResult<PyFiCarinoLinkedResult> {
    let periods = periods
        .into_iter()
        .map(|period| period.borrow(py).inner.clone())
        .collect::<Vec<_>>();
    let inner = py
        .detach(|| finstack_quant_portfolio::fi_attribution::campisi_carino_link(&periods))
        .map_err(portfolio_to_py)?;
    Ok(PyFiCarinoLinkedResult { inner })
}
/// Register Campisi attribution functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyFiAttributionResult>()?;
    m.add_class::<PyFiAttributionConfig>()?;
    m.add_class::<PyFiPositionSnapshot>()?;
    m.add_class::<PyFiQuote>()?;
    m.add_class::<PyFiQuoteLeg>()?;
    m.add_class::<PyFiReportingBasis>()?;
    m.add_class::<PyFiCarinoLinkedResult>()?;
    m.add_function(wrap_pyfunction!(campisi_attribution, m)?)?;
    m.add_function(wrap_pyfunction!(campisi_carino_link, m)?)?;
    Ok(())
}
