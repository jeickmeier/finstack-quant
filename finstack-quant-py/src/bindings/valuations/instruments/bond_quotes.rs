//! Typed bond quote set (`BondQuoteSet`, `compute_quotes`).

use pyo3::prelude::*;

use finstack_quant_valuations::instruments::fixed_income::BondQuoteInput;
use finstack_quant_valuations::instruments::fixed_income::bond::pricing::quote_conversions::{
    self, BondQuoteSet,
};

use super::PyBond;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::date_utils::py_to_date;
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_quotes", "BondQuoteSet")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "BondQuoteSet",
    frozen
)]
#[derive(Clone)]
pub struct PyBondQuoteSet {
    /// Inner canonical Rust quote set.
    pub(crate) inner: BondQuoteSet,
}

crate::bindings::macros::wire_methods!(
    PyBondQuoteSet,
    BondQuoteSet,
    "BondQuoteSet",
    module = "finstack_quant.valuations.instruments._bond_quotes"
);

crate::bindings::macros::serde_repr!(PyBondQuoteSet, "BondQuoteSet");

impl PyBondQuoteSet {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        crate::bindings::core::table::PyArrowTable::from_envelope(
            &self.inner.to_table().map_err(crate::errors::core_to_py)?,
        )
    }
}

crate::bindings::macros::tabular_methods!(
    PyBondQuoteSet,
    "BondQuoteSet",
    module = "finstack_quant.valuations.instruments._bond_quotes"
);

crate::bindings::macros::py_getters!(PyBondQuoteSet("BondQuoteSet", module = "finstack_quant.valuations.instruments._bond_quotes") |s| {
    clean_price_currency -> f64 = s.inner.clean_price_currency;

    clean_price_pct -> f64 = s.inner.clean_price_pct;

    dirty_price_currency -> f64 = s.inner.dirty_price_currency;

    ytm -> Option<f64> = s.inner.ytm;

    ytw -> Option<f64> = s.inner.ytw;

    z_spread -> Option<f64> = s.inner.z_spread;

    discount_margin -> Option<f64> = s.inner.discount_margin;

    oas -> Option<f64> = s.inner.oas;

    asw_par -> Option<f64> = s.inner.asw_par;

    asw_market -> Option<f64> = s.inner.asw_market;

    i_spread -> Option<f64> = s.inner.i_spread;

    japanese_simple_yield -> Option<f64> = s.inner.japanese_simple_yield;

    moosmuller_ytm -> Option<f64> = s.inner.moosmuller_ytm;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_quotes", "compute_quotes")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, as_of, quote_input)")]
fn compute_quotes(
    py: Python<'_>,
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    quote_input: &Bound<'_, PyAny>,
) -> PyResult<PyBondQuoteSet> {
    let market = &market.inner;
    let as_of = py_to_date(as_of)?;
    let quote_input: BondQuoteInput =
        crate::bindings::json_bridge::py_to_serde(py, quote_input, "BondQuoteInput")?;
    let bond = &bond.inner;
    let inner = py
        .detach(|| {
            quote_conversions::compute_quotes(
                bond,
                market,
                as_of,
                quote_input,
                finstack_quant_calibration::recalibration::pricing_options(),
            )
        })
        .map_err(core_to_py)?;
    Ok(PyBondQuoteSet { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_quotes", "price_from_asw_par")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, as_of, asw_par)")]
fn price_from_asw_par(
    py: Python<'_>,
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    asw_par: f64,
) -> PyResult<f64> {
    let market = &market.inner;
    let as_of = py_to_date(as_of)?;
    let bond = &bond.inner;
    py.detach(|| quote_conversions::price_from_asw_par(bond, market, as_of, asw_par))
        .map_err(core_to_py)
}

pub(crate) const EXPORTS: &[&str] = &["BondQuoteSet", "compute_quotes", "price_from_asw_par"];

/// Register the quote set on the instruments submodule.
pub(crate) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBondQuoteSet>()?;
    m.add_function(pyo3::wrap_pyfunction!(compute_quotes, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(price_from_asw_par, m)?)?;
    Ok(())
}
