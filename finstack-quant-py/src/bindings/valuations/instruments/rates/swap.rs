//! InterestRateSwap Python bindings.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;

use super::super::super::convert::attributes_from_py;
use super::super::legs::{PyFixedLegSpec, PyFloatLegSpec};
use crate::bindings::valuations::convert::opt_serde_to_py;

use finstack_quant_valuations::instruments::rates::irs::InterestRateSwapBuilder;

py_typed_instrument!(
    PyInterestRateSwap("InterestRateSwap"),
    finstack_quant_valuations::instruments::rates::irs::InterestRateSwap,
    PyInterestRateSwapBuilder("InterestRateSwapBuilder"),
    InterestRateSwapBuilder,
    InterestRateSwap,
    module = "finstack_quant.valuations.instruments._rates.swap",
    seed = finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyInterestRateSwap {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swap", "InterestRateSwap.from_conventions")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn from_conventions(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = crate::bindings::module_utils::py_to_serde::<
            finstack_quant_valuations::instruments::rates::irs::ConventionSwapParams,
        >(params.py(), params, "ConventionSwapParams")?;
        finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::from_conventions(
            params,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.swap", "InterestRateSwap.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyInterestRateSwap("InterestRateSwap", module = "finstack_quant.valuations.instruments._rates.swap") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    side -> PyResult<String> = label(&s.inner.side);

    fixed_leg -> PyFixedLegSpec = PyFixedLegSpec::from_inner(s.inner.fixed_leg.clone());

    float_leg -> PyFloatLegSpec = PyFloatLegSpec::from_inner(s.inner.float_leg.clone());

    adjust_fixed_accrual_dates -> bool = s.inner.adjust_fixed_accrual_dates;

    adjust_float_accrual_dates -> bool = s.inner.adjust_float_accrual_dates;
});

py_builder_setters!(PyInterestRateSwapBuilder("InterestRateSwapBuilder", module = "finstack_quant.valuations.instruments._rates.swap") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    side(value: &str) {
        let side = parse_label(value, "side")?;
    } => |b| b.side(side);
    #[pyo3(text_signature = "($self, value)")]
    fixed_leg(value: PyRef<'_, PyFixedLegSpec>) => |b| b.fixed_leg(value.inner.clone());
    #[pyo3(text_signature = "($self, value)")]
    float_leg(value: PyRef<'_, PyFloatLegSpec>) => |b| b.float_leg(value.inner.clone());
    #[pyo3(text_signature = "($self, value)")]
    adjust_fixed_accrual_dates(value: bool) => |b| b.adjust_fixed_accrual_dates(value);
    #[pyo3(text_signature = "($self, value)")]
    adjust_float_accrual_dates(value: bool) => |b| b.adjust_float_accrual_dates(value);
    #[pyo3(text_signature = "($self, value)")]
    margin_spec(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec = crate::bindings::margin::types::extract_otc_margin_spec(py, value)?;
    } => |b| b.margin_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyInterestRateSwap("InterestRateSwap", module = "finstack_quant.valuations.instruments._rates.swap") |s, py, 'py| {
    margin_spec -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.margin_spec.as_ref());
});
