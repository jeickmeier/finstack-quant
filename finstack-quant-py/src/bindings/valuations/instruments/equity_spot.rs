//! An equity holding with a quoted or market-observed share price.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::spot::{Equity, EquityBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyEquity("Equity"),
    Equity,
    PyEquityBuilder("EquityBuilder"),
    EquityBuilder,
    module = "finstack_quant.valuations.instruments._equity_spot",
    seed = Equity::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyEquity("Equity", module = "finstack_quant.valuations.instruments._equity_spot") |s| {
    ticker -> String = s.inner.ticker.clone();

    currency -> String = s.inner.currency.to_string();

    quantity -> Option<f64> = s.inner.quantity;

    quoted_spot -> Option<f64> = s.inner.quoted_spot;

    spot_id -> Option<String> = s.inner.spot_id.as_ref().map(ToString::to_string);

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
});

py_builder_setters!(PyEquityBuilder("EquityBuilder", module = "finstack_quant.valuations.instruments._equity_spot") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    ticker(value: &str) {
        let value = value.to_owned();
    } => |b| b.ticker(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    quantity(value: Option<f64>) => |b| b.quantity_opt(value);
    quoted_spot(value: Option<f64>) => |b| b.quoted_spot_opt(value);
    spot_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.spot_id_opt(value);
    div_yield_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.div_yield_id_opt(value);
    discrete_dividends(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::json_bridge::py_to_serde(value.py(), value, "discrete_dividends")?;
    } => |b| b.discrete_dividends(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyEquity("Equity", module = "finstack_quant.valuations.instruments._equity_spot") |s, py, 'py| {
    discrete_dividends -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.discrete_dividends);
});

#[pymethods]
impl PyEquity {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._equity_spot", "Equity.forward_price_per_share")]
    #[pyo3(text_signature = "($self, market, as_of, delivery_date)")]
    fn forward_price_per_share(
        &self,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        delivery_date: &Bound<'_, PyAny>,
    ) -> PyResult<crate::bindings::core::money::PyMoney> {
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        let delivery_date = crate::bindings::date_utils::py_to_date(delivery_date)?;
        self.inner
            .forward_price_per_share(&market.inner, as_of, delivery_date)
            .map(crate::bindings::core::money::PyMoney::from_inner)
            .map_err(crate::errors::core_to_py)
    }
}
