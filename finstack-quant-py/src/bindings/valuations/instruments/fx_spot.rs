//! A spot FX receipt with optional domestic discounting.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_spot::{FxSpot, FxSpotBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxSpot("FxSpot"),
    FxSpot,
    PyFxSpotBuilder("FxSpotBuilder"),
    FxSpotBuilder,
    FxSpot,
    module = "finstack_quant.valuations.instruments._fx_spot",
    seed = FxSpot::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyFxSpot {
    #[doc = pydoc!("finstack_quant.valuations.instruments._fx_spot", "FxSpot.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        FxSpot::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFxSpot("FxSpot", module = "finstack_quant.valuations.instruments._fx_spot") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    settlement_days -> Option<u32> = s.inner.settlement_days;

    quoted_spot -> Option<f64> = s.inner.quoted_spot;

    domestic_discount_curve_id -> Option<String> = s
        .inner
        .domestic_discount_curve_id
        .as_ref()
        .map(ToString::to_string);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    base_calendar_id -> Option<String> = s
        .inner
        .base_calendar_id
        .as_ref()
        .map(ToString::to_string);

    quote_calendar_id -> Option<String> = s
        .inner
        .quote_calendar_id
        .as_ref()
        .map(ToString::to_string);
});

py_builder_setters!(PyFxSpotBuilder("FxSpotBuilder", module = "finstack_quant.valuations.instruments._fx_spot") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    settlement_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.settlement_date_opt(value);
    settlement_days(value: Option<u32>) => |b| b.settlement_days_opt(value);
    quoted_spot(value: Option<f64>) => |b| b.quoted_spot_opt(value);
    domestic_discount_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.domestic_discount_curve_id_opt(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    base_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.base_calendar_id_opt(value);
    quote_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.quote_calendar_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxSpot("FxSpot", module = "finstack_quant.valuations.instruments._fx_spot") |s, py, 'py| {
    settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .settlement_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
});
