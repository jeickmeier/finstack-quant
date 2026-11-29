//! A private-markets fund valued from its dated commitments and cash calls.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::private_markets_fund::{
    PrivateMarketsFund, PrivateMarketsFundBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyPrivateMarketsFund("PrivateMarketsFund"),
    PrivateMarketsFund,
    PyPrivateMarketsFundBuilder("PrivateMarketsFundBuilder"),
    PrivateMarketsFundBuilder,
    PrivateMarketsFund,
    module = "finstack_quant.valuations.instruments._private_markets_fund",
    seed = PrivateMarketsFund::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyPrivateMarketsFund {
    #[doc = pydoc!("finstack_quant.valuations.instruments._private_markets_fund", "PrivateMarketsFund.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        PrivateMarketsFund::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyPrivateMarketsFund("PrivateMarketsFund", module = "finstack_quant.valuations.instruments._private_markets_fund") |s| {
    currency -> String = s.inner.currency.to_string();

    discount_curve_id -> Option<String> = s.inner .discount_curve_id .as_ref() .map(ToString::to_string);

    unrealized_nav -> Option<PyMoney> = s.inner.unrealized_nav.map(PyMoney::from_inner);
});

py_builder_setters!(PyPrivateMarketsFundBuilder("PrivateMarketsFundBuilder", module = "finstack_quant.valuations.instruments._private_markets_fund") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    waterfall_spec(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "waterfall_spec")?;
    } => |b| b.waterfall_spec(value);
    events(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "events")?;
    } => |b| b.events(value);
    discount_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.discount_curve_id_opt(value);
    unrealized_nav(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.unrealized_nav_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyPrivateMarketsFund("PrivateMarketsFund", module = "finstack_quant.valuations.instruments._private_markets_fund") |s, py, 'py| {
    waterfall_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.waterfall_spec);
    events -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.events);
});
