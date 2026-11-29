//! An equity residual after the specified real-estate funding claims.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::real_estate::{
    LeveredRealEstateEquity, LeveredRealEstateEquityBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyLeveredRealEstateEquity("LeveredRealEstateEquity"),
    LeveredRealEstateEquity,
    PyLeveredRealEstateEquityBuilder("LeveredRealEstateEquityBuilder"),
    LeveredRealEstateEquityBuilder,
    LeveredRealEstateEquity,
    module = "finstack_quant.valuations.instruments._levered_real_estate_equity",
    seed = LeveredRealEstateEquity::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyLeveredRealEstateEquity {
    #[doc = pydoc!("finstack_quant.valuations.instruments._levered_real_estate_equity", "LeveredRealEstateEquity.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        LeveredRealEstateEquity::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyLeveredRealEstateEquity("LeveredRealEstateEquity", module = "finstack_quant.valuations.instruments._levered_real_estate_equity") |s| {
    currency -> String = s.inner.currency.to_string();
});

py_builder_setters!(PyLeveredRealEstateEquityBuilder("LeveredRealEstateEquityBuilder", module = "finstack_quant.valuations.instruments._levered_real_estate_equity") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    asset(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "asset")?;
    } => |b| b.asset(value);
    financing(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "financing")?;
    } => |b| b.financing(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyLeveredRealEstateEquity("LeveredRealEstateEquity", module = "finstack_quant.valuations.instruments._levered_real_estate_equity") |s, py, 'py| {
    asset -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.asset);
    financing -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.financing);
});
