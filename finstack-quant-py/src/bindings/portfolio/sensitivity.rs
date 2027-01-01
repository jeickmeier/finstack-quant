//! Python bindings for the portfolio factor-model sensitivity engines.
//!
//! Wraps `finstack_quant_portfolio::sensitivity` to expose delta-based and
//! full-repricing factor sensitivities from Python, with Arrow table export.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::models::factor::sensitivity::PySensitivityMatrix;
use crate::bindings::portfolio::container::PyPortfolio;
use crate::errors::{core_to_py, portfolio_to_py};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "FactorPnlProfile")]
#[pyclass(name = "FactorPnlProfile", module = "finstack_quant.portfolio", frozen)]
#[derive(Clone)]
struct PyFactorPnlProfile {
    inner: finstack_quant_portfolio::sensitivity::FactorPnlProfile,
}

plot_accessor!(
    PyFactorPnlProfile,
    "FactorPnlProfile",
    module = "finstack_quant.portfolio._sensitivity"
);

wire_methods!(
    PyFactorPnlProfile,
    finstack_quant_portfolio::sensitivity::FactorPnlProfile,
    "FactorPnlProfile",
    module = "finstack_quant.portfolio._sensitivity"
);
py_getters!(PyFactorPnlProfile("FactorPnlProfile", module = "finstack_quant.portfolio._sensitivity") |s| {
    base_currency -> String = s.inner.base_currency.to_string();
    factor_id -> String = s.inner.factor_id.to_string();
    position_ids -> Vec<String> = s.inner.position_ids.clone();
    shifts -> Vec<f64> = s.inner.shifts.clone();
    bump_size -> f64 = s.inner.bump_size;
    bump_units -> PyResult<String> = crate::bindings::extract::label(&s.inner.bump_units);
    position_pnls -> Vec<Vec<f64>> = s.inner.position_pnls.clone();
});
serde_getters!(
    PyFactorPnlProfile(
        "FactorPnlProfile",
        module = "finstack_quant.portfolio._sensitivity"
    ) | s
        | {
            coordinate = &s.inner.coordinate;
        }
);
serde_repr!(PyFactorPnlProfile, "FactorPnlProfile");

impl PyFactorPnlProfile {
    fn from_inner(inner: finstack_quant_portfolio::sensitivity::FactorPnlProfile) -> Self {
        Self { inner }
    }
}

impl PyFactorPnlProfile {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyFactorPnlProfile,
    "FactorPnlProfile",
    module = "finstack_quant.portfolio._sensitivity",
    index = "move"
);

/// Deserialize factor definitions from a list of dicts or
/// ``pandas.DataFrame``.
fn extract_factors(
    py: Python<'_>,
    factors: &Bound<'_, PyAny>,
) -> PyResult<Vec<finstack_quant_factor::FactorDefinition>> {
    if let Ok(typed) = factors.extract::<Vec<PyRef<'_, crate::bindings::models::factor::definitions::PyFactorDefinition>>>() {
        return Ok(typed.into_iter().map(|factor| factor.inner.clone()).collect());
    }
    extract_records(py, factors, "factors")
}

/// Deserialize an optional ``BumpSizeConfig`` from a dict.
fn extract_bump_config(
    py: Python<'_>,
    bump_config: Option<&Bound<'_, PyAny>>,
) -> PyResult<Option<finstack_quant_factor::BumpSizeConfig>> {
    bump_config
        .map(|obj| extract_records(py, obj, "bump_config"))
        .transpose()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "compute_factor_sensitivities")]
#[pyfunction]
#[pyo3(signature = (portfolio, factors, market, as_of, bump_config=None))]
fn compute_factor_sensitivities(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    factors: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    bump_config: Option<&Bound<'_, PyAny>>,
) -> PyResult<PySensitivityMatrix> {
    let portfolio = &portfolio.inner;
    let factors = extract_factors(py, factors)?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    let bump_config = extract_bump_config(py, bump_config)?;
    py.detach(move || {
        finstack_quant_portfolio::sensitivity::compute_factor_sensitivities(
            portfolio,
            &factors,
            market,
            as_of,
            bump_config,
        )
    })
    .map(PySensitivityMatrix::from_inner)
    .map_err(portfolio_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "compute_pnl_profiles")]
#[pyfunction]
#[pyo3(signature = (portfolio, factors, market, as_of, bump_config=None, n_points=None))]
fn compute_pnl_profiles(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    factors: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    bump_config: Option<&Bound<'_, PyAny>>,
    n_points: Option<usize>,
) -> PyResult<Vec<PyFactorPnlProfile>> {
    let portfolio = &portfolio.inner;
    let factors = extract_factors(py, factors)?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    let bump_config = extract_bump_config(py, bump_config)?;
    py.detach(move || {
        finstack_quant_portfolio::sensitivity::compute_pnl_profiles(
            portfolio,
            &factors,
            market,
            as_of,
            bump_config,
            n_points,
        )
    })
    .map(|profiles| {
        profiles
            .into_iter()
            .map(PyFactorPnlProfile::from_inner)
            .collect()
    })
    .map_err(portfolio_to_py)
}

/// Register factor-model functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyFactorPnlProfile>()?;
    m.add_function(pyo3::wrap_pyfunction!(compute_factor_sensitivities, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_pnl_profiles, m)?)?;
    Ok(())
}
