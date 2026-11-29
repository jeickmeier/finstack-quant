//! A listed future on an equity or index.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::equity_future::{
    EquityFuture, EquityFutureBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use super::listed::PyListedFutureTerms;

py_typed_instrument!(
    PyEquityFuture("EquityFuture"),
    EquityFuture,
    PyEquityFutureBuilder("EquityFutureBuilder"),
    EquityFutureBuilder,
    EquityFuture,
    module = "finstack_quant.valuations.instruments._equity_future",
    seed = EquityFuture::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyEquityFuture {
    #[doc = pydoc!("finstack_quant.valuations.instruments._equity_future", "EquityFuture.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        EquityFuture::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyEquityFuture("EquityFuture", module = "finstack_quant.valuations.instruments._equity_future") |s| {
    terms -> PyListedFutureTerms = PyListedFutureTerms {
        inner: s.inner.terms.clone(),
    };

    underlying_ticker -> String = s.inner.underlying_ticker.clone();

    underlying_currency -> String = s.inner.underlying_currency.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);

    vol_surface_id -> Option<String> = s.inner.vol_surface_id.as_ref().map(ToString::to_string);
});

py_builder_setters!(PyEquityFutureBuilder("EquityFutureBuilder", module = "finstack_quant.valuations.instruments._equity_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    terms(value: &PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    underlying_ticker(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying_ticker")?;
    } => |b| b.underlying_ticker(value);
    underlying_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.underlying_currency(value);
    discount_curve_id(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "discount_curve_id")?;
    } => |b| b.discount_curve_id(value);
    spot_id(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "spot_id")?;
    } => |b| b.spot_id(value);
    div_yield_id(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "div_yield_id")?;
    } => |b| b.div_yield_id_opt(value);
    discrete_dividends(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "discrete_dividends")?;
    } => |b| b.discrete_dividends(value);
    vol_surface_id(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "vol_surface_id")?;
    } => |b| b.vol_surface_id_opt(value);
    quanto(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "quanto")?;
    } => |b| b.quanto_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyEquityFuture("EquityFuture", module = "finstack_quant.valuations.instruments._equity_future") |s, py, 'py| {
    discrete_dividends -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = {
        s.inner
            .discrete_dividends
            .iter()
            .map(|(date, amount)| {
                crate::bindings::date_utils::date_to_py(py, *date)
                    .map(|day| (day.into_any(), *amount))
            })
            .collect()
    };
    quanto -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.quanto);
});
