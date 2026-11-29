//! A real-estate asset with explicit leases and cash-flow valuation assumptions.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::real_estate::{
    RealEstateAsset, RealEstateAssetBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

type PyDatedAmounts<'py> = Vec<(Bound<'py, PyAny>, f64)>;

py_typed_instrument!(
    PyRealEstateAsset("RealEstateAsset"),
    RealEstateAsset,
    PyRealEstateAssetBuilder("RealEstateAssetBuilder"),
    RealEstateAssetBuilder,
    RealEstateAsset,
    module = "finstack_quant.valuations.instruments._real_estate_asset",
    seed = RealEstateAsset::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyRealEstateAsset {
    #[doc = pydoc!("finstack_quant.valuations.instruments._real_estate_asset", "RealEstateAsset.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        RealEstateAsset::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyRealEstateAsset("RealEstateAsset", module = "finstack_quant.valuations.instruments._real_estate_asset") |s| {
    currency -> String = s.inner.currency.to_string();

    discount_rate -> Option<f64> = s.inner.discount_rate;

    cap_rate -> Option<f64> = s.inner.cap_rate;

    stabilized_noi -> Option<f64> = s.inner.stabilized_noi;

    terminal_cap_rate -> Option<f64> = s.inner.terminal_cap_rate;

    terminal_growth_rate -> Option<f64> = s.inner.terminal_growth_rate;

    sale_price -> Option<PyMoney> = s.inner.sale_price.map(PyMoney::from_inner);

    purchase_price -> Option<PyMoney> = s.inner.purchase_price.map(PyMoney::from_inner);

    acquisition_costs -> Vec<PyMoney> = s.inner .acquisition_costs .iter() .copied() .map(PyMoney::from_inner) .collect();

    disposition_cost_decimal -> Option<f64> = s.inner.disposition_cost_decimal;

    disposition_costs -> Vec<PyMoney> = s.inner .disposition_costs .iter() .copied() .map(PyMoney::from_inner) .collect();

    appraisal_value -> Option<PyMoney> = s.inner.appraisal_value.map(PyMoney::from_inner);

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
});

py_builder_setters!(PyRealEstateAssetBuilder("RealEstateAssetBuilder", module = "finstack_quant.valuations.instruments._real_estate_asset") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    valuation_method(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "valuation_method")?;
    } => |b| b.valuation_method(value);
    property_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "property_type")?;
    } => |b| b.property_type_opt(value);
    noi_schedule(value: PyDatedAmounts<'_>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.noi_schedule(value);
    capex_schedule(value: Option<PyDatedAmounts<'_>>) {
        let value = value
            .as_deref()
            .map(crate::bindings::date_utils::dated_values_from_py)
            .transpose()?;
    } => |b| b.capex_schedule_opt(value);
    discount_rate(value: Option<f64>) => |b| b.discount_rate_opt(value);
    cap_rate(value: Option<f64>) => |b| b.cap_rate_opt(value);
    stabilized_noi(value: Option<f64>) => |b| b.stabilized_noi_opt(value);
    terminal_cap_rate(value: Option<f64>) => |b| b.terminal_cap_rate_opt(value);
    terminal_growth_rate(value: Option<f64>) => |b| b.terminal_growth_rate_opt(value);
    sale_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.sale_date_opt(value);
    sale_price(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.sale_price_opt(value);
    purchase_price(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.purchase_price_opt(value);
    acquisition_costs(value: Vec<Py<PyMoney>>) {
        let value = value.into_iter().map(|amount| amount.get().inner).collect();
    } => |b| b.acquisition_costs(value);
    disposition_cost_decimal(value: Option<f64>) => |b| b.disposition_cost_decimal_opt(value);
    disposition_costs(value: Vec<Py<PyMoney>>) {
        let value = value.into_iter().map(|amount| amount.get().inner).collect();
    } => |b| b.disposition_costs(value);
    appraisal_value(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.appraisal_value_opt(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyRealEstateAsset("RealEstateAsset", module = "finstack_quant.valuations.instruments._real_estate_asset") |s, py, 'py| {
    valuation_method -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.valuation_method);
    property_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.property_type);
    noi_schedule -> PyResult<PyDatedAmounts<'py>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.noi_schedule);
    capex_schedule -> PyResult<Option<PyDatedAmounts<'py>>> = {
        s.inner
            .capex_schedule
            .as_ref()
            .map(|schedule| {
                schedule
                    .iter()
                    .map(|(date, amount)| {
                        crate::bindings::date_utils::date_to_py(py, *date)
                            .map(|date| (date, *amount))
                    })
                    .collect()
            })
            .transpose()
    };
    sale_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .sale_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
});
