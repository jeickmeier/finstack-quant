//! Swaption Python bindings.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::py_to_serde;
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::super::super::convert::attributes_from_py;
use super::super::legs::{PyFixedLegSpec, PyFloatLegSpec};
use crate::bindings::json_bridge::opt_serde_to_py;

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::rates::swaption::SwaptionBuilder;

py_typed_instrument!(
    PySwaption("Swaption"),
    finstack_quant_valuations::instruments::rates::swaption::Swaption,
    PySwaptionBuilder("SwaptionBuilder"),
    SwaptionBuilder,
    module = "finstack_quant.valuations.instruments._rates.swaption",
    seed = finstack_quant_valuations::instruments::rates::swaption::Swaption::builder(),
    example,
);

#[pymethods]
impl PySwaption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swaption", "Swaption.forward_swap_rate")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn forward_swap_rate(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        py.detach(|| self.inner.forward_swap_rate(market, as_of))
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swaption", "Swaption.implied_vol")]
    #[pyo3(text_signature = "($self, market, as_of, target_premium, controls)")]
    fn implied_vol(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_premium: &PyMoney,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let target_premium = target_premium.inner;
        let controls: finstack_quant_models::closed_form::IvControls =
            py_to_serde(py, controls, "controls")?;
        py.detach(|| {
            self.inner
                .implied_vol(market, as_of, target_premium, &controls)
        })
        .map_err(core_to_py)
    }
}

py_getters!(PySwaption("Swaption", module = "finstack_quant.valuations.instruments._rates.swaption") |s| {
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
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    option_type(value: &str) {
        let option_type = parse_label(value, "option_type")?;
    } => |b| b.option_type(option_type);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    expiry(value: &Bound<'_, PyAny>) {
        let expiry = py_to_date(value)?;
    } => |b| b.expiry(expiry);
    settlement(value: &str) {
        let settlement = parse_label(value, "settlement")?;
    } => |b| b.settlement(settlement);
    cash_settlement_method(value: &str) {
        let method = parse_label(value, "cash_settlement_method")?;
    } => |b| b.cash_settlement_method(method);
    vol_model(value: &str) {
        let vol_model = parse_label(value, "vol_model")?;
    } => |b| b.vol_model(vol_model);
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value.to_string()));
    underlying_fixed_leg(value: PyRef<'_, PyFixedLegSpec>) => |b| b.underlying_fixed_leg(value.inner.clone());
    underlying_float_leg(value: PyRef<'_, PyFloatLegSpec>) => |b| b.underlying_float_leg(value.inner.clone());
    sabr_params(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let sabr_params: finstack_quant_models::volatility::sabr::SabrParameters =
            py_to_serde(py, value, "sabr_params")?;
    } => |b| b.sabr_params(sabr_params);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PySwaption("Swaption", module = "finstack_quant.valuations.instruments._rates.swaption") |s, py, 'py| {
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
    sabr_params -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.sabr_params.as_ref());
});
