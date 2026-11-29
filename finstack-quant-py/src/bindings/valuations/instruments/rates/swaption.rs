//! Swaption Python bindings.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::module_utils::py_to_serde;
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::super::super::convert::attributes_from_py;
use super::super::legs::{PyFixedLegSpec, PyFloatLegSpec};
use crate::bindings::valuations::convert::opt_serde_to_py;

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::rates::swaption::SwaptionBuilder;

py_typed_instrument!(
    PySwaption("Swaption"),
    finstack_quant_valuations::instruments::rates::swaption::Swaption,
    PySwaptionBuilder("SwaptionBuilder"),
    SwaptionBuilder,
    Swaption,
    module = "finstack_quant.valuations.instruments._rates.swaption",
    seed = finstack_quant_valuations::instruments::rates::swaption::Swaption::builder(),
);

#[pymethods]
impl PySwaption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swaption", "Swaption.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_valuations::instruments::rates::swaption::Swaption::example()
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swaption", "Swaption.forward_swap_rate")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn forward_swap_rate(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let market = market.inner.clone();
        let as_of = py_to_date(as_of)?;
        let inner = self.inner.clone();
        py.detach(move || inner.forward_swap_rate(&market, as_of))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swaption", "Swaption.get_strike")]
    #[pyo3(text_signature = "($self)")]
    fn get_strike(&self) -> f64 {
        self.inner.get_strike().as_f64()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swaption", "Swaption.get_underlying_start_date")]
    #[pyo3(text_signature = "($self)")]
    fn get_underlying_start_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_underlying_start_date())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swaption", "Swaption.get_underlying_maturity")]
    #[pyo3(text_signature = "($self)")]
    fn get_underlying_maturity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_underlying_maturity())
    }
}

py_instrument_getters!(PySwaption("Swaption", module = "finstack_quant.valuations.instruments._rates.swaption") |s| {
    option_type -> PyResult<String> = label(&s.inner.option_type);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    settlement -> PyResult<String> = label(&s.inner.settlement);

    cash_settlement_method -> PyResult<String> = label(&s.inner.cash_settlement_method);

    vol_model -> PyResult<String> = label(&s.inner.vol_model);

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    underlying_fixed_leg -> PyFixedLegSpec =
        PyFixedLegSpec::from_inner(s.inner.underlying_fixed_leg.clone());

    underlying_float_leg -> PyFloatLegSpec =
        PyFloatLegSpec::from_inner(s.inner.underlying_float_leg.clone());
});

py_builder_setters!(PySwaptionBuilder("SwaptionBuilder", module = "finstack_quant.valuations.instruments._rates.swaption") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    option_type(value: &str) {
        let option_type = parse_label(value, "option_type")?;
    } => |b| b.option_type(option_type);
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    expiry(value: &Bound<'_, PyAny>) {
        let expiry = py_to_date(value)?;
    } => |b| b.expiry(expiry);
    #[pyo3(text_signature = "($self, value)")]
    settlement(value: &str) {
        let settlement = parse_label(value, "settlement")?;
    } => |b| b.settlement(settlement);
    #[pyo3(text_signature = "($self, value)")]
    cash_settlement_method(value: &str) {
        let method = parse_label(value, "cash_settlement_method")?;
    } => |b| b.cash_settlement_method(method);
    #[pyo3(text_signature = "($self, value)")]
    vol_model(value: &str) {
        let vol_model = parse_label(value, "vol_model")?;
    } => |b| b.vol_model(vol_model);
    #[pyo3(text_signature = "($self, value)")]
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    underlying_fixed_leg(value: PyRef<'_, PyFixedLegSpec>) => |b| b.underlying_fixed_leg(value.inner.clone());
    #[pyo3(text_signature = "($self, value)")]
    underlying_float_leg(value: PyRef<'_, PyFloatLegSpec>) => |b| b.underlying_float_leg(value.inner.clone());
    #[pyo3(text_signature = "($self, value)")]
    sabr_params(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let sabr_params: finstack_quant_models::volatility::sabr::SabrParameters =
            py_to_serde(py, value, "sabr_params")?;
    } => |b| b.sabr_params(sabr_params);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PySwaption("Swaption", module = "finstack_quant.valuations.instruments._rates.swaption") |s, py, 'py| {
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
    sabr_params -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.sabr_params.as_ref());
});
