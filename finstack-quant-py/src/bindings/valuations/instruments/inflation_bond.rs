//! Typed inflation-linked bond construction and pricing.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::{PyDayCount, extract_day_count};
use crate::bindings::core::dates::schedule::{PyStubKind, extract_stub_kind};
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::money::{PyMoney, decimal_from_py, decimal_to_py};
use crate::bindings::date_utils::{date_to_py, opt_date_to_py, opt_py_to_date, py_to_date};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use crate::errors::core_to_py;
use finstack_quant_core::market_data::scalars::InflationLag;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::inflation_linked_bond::{
    InflationLinkedBond, InflationLinkedBondBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyInflationLinkedBond("InflationLinkedBond"),
    InflationLinkedBond,
    PyInflationLinkedBondBuilder("InflationLinkedBondBuilder"),
    InflationLinkedBondBuilder,
    module = "finstack_quant.valuations.instruments._inflation_bond",
    seed = InflationLinkedBond::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyInflationLinkedBond("InflationLinkedBond", module = "finstack_quant.valuations.instruments._inflation_bond") |s| {
    indexation_method -> PyResult<String> = label(&s.inner.indexation_method);
    deflation_protection -> PyResult<String> = label(&s.inner.deflation_protection);
    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);
    real_yield_convention -> PyResult<String> = label(&s.inner.real_yield_convention);
    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);
    base_cpi -> f64 = s.inner.base_cpi;
    lag -> String = s.inner.lag.to_string();
    floor_vol_surface_id -> Option<String> = s.inner.floor_vol_surface_id.as_ref().map(ToString::to_string);
    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    inflation_index_id -> String = s.inner.inflation_index_id.to_string();
    nominal_benchmark_bond -> Option<super::bond::PyBond> = s.inner.nominal_benchmark_bond.as_deref().cloned().map(|inner| super::bond::PyBond { inner });
});

py_builder_setters!(PyInflationLinkedBondBuilder("InflationLinkedBondBuilder", module = "finstack_quant.valuations.instruments._inflation_bond") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    issue_date(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.issue_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.maturity(value);
    real_coupon(value: &Bound<'_, PyAny>) {
        let value = decimal_from_py(value)?;
    } => |b| b.real_coupon(value);
    frequency(value: &Bound<'_, PyAny>) {
        let value = extract_tenor(value)?;
    } => |b| b.frequency(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    base_date(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.base_date(value);
    base_cpi(value: f64) => |b| b.base_cpi(value);
    indexation_method(value: &str) {
        let value = parse_label(value, "indexation_method")?;
    } => |b| b.indexation_method(value);
    lag(value: &str) {
        let value = value.parse::<InflationLag>().map_err(core_to_py)?;
    } => |b| b.lag(value);
    deflation_protection(value: &str) {
        let value = parse_label(value, "deflation_protection")?;
    } => |b| b.deflation_protection(value);
    floor_vol_surface_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.floor_vol_surface_id(value);
    business_day_convention(value: &str) {
        let value = parse_label(value, "business_day_convention")?;
    } => |b| b.business_day_convention(value);
    real_yield_convention(value: &str) {
        let value = parse_label(value, "real_yield_convention")?;
    } => |b| b.real_yield_convention(value);
    real_yield_solver_controls(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "real_yield_solver_controls")?,
            None => None,
        };
    } => |b| b.real_yield_solver_controls_opt(value);
    nominal_benchmark_bond(value: Option<&super::bond::PyBond>) {
        let value = value.map(|bond| Box::new(bond.inner.clone()));
    } => |b| b.nominal_benchmark_bond_opt(value);
    index_ratio_reference_date(value: Option<&Bound<'_, PyAny>>) {
        let value = opt_py_to_date(value)?;
    } => |b| b.index_ratio_reference_date_opt(value);
    stub(value: &Bound<'_, PyAny>) {
        let value = extract_stub_kind(value)?;
    } => |b| b.stub(value);
    calendar_id(value: &str) {
        let value = CalendarId::new(value);
    } => |b| b.calendar_id(value);
    discount_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.discount_curve_id(value);
    inflation_series(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::json_bridge::py_to_serde(value.py(), value, "inflation_series")?;
    } => |b| b.inflation_series(value);
    inflation_index_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.inflation_index_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyInflationLinkedBond("InflationLinkedBond", module = "finstack_quant.valuations.instruments._inflation_bond") |s, py, 'py| {
    inflation_series -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.inflation_series);
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    real_coupon -> PyResult<Bound<'py, PyAny>> = decimal_to_py(py, s.inner.real_coupon);
    base_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.base_date);
    real_yield_solver_controls -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.real_yield_solver_controls.as_ref());
    index_ratio_reference_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.index_ratio_reference_date);
});

#[pymethods]
impl PyInflationLinkedBond {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._inflation_bond", "InflationLinkedBond.real_yield_with_convention")]
    #[pyo3(text_signature = "($self, clean_price, as_of, convention, controls)")]
    fn real_yield_with_convention(
        &self,
        clean_price: f64,
        as_of: &Bound<'_, PyAny>,
        convention: &str,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let as_of = py_to_date(as_of)?;
        let convention = parse_label(convention, "convention")?;
        let controls =
            crate::bindings::json_bridge::py_to_serde(controls.py(), controls, "controls")?;
        self.inner
            .real_yield_with_convention(clean_price, as_of, convention, controls)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._inflation_bond", "InflationLinkedBond.real_duration_with_convention")]
    #[pyo3(signature = (as_of, convention, controls=None))]
    #[pyo3(text_signature = "($self, as_of, convention, controls=None)")]
    fn real_duration_with_convention(
        &self,
        as_of: &Bound<'_, PyAny>,
        convention: &str,
        controls: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<f64> {
        let as_of = py_to_date(as_of)?;
        let convention = parse_label(convention, "convention")?;
        let controls = match controls {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "controls")?,
            None => None,
        };
        self.inner
            .real_duration_with_convention(as_of, convention, controls)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._inflation_bond", "InflationLinkedBond.breakeven_inflation_vs_bond")]
    #[pyo3(text_signature = "($self, nominal_bond, nominal_clean_price_pct, market, as_of)")]
    fn breakeven_inflation_vs_bond(
        &self,
        py: Python<'_>,
        nominal_bond: PyRef<'_, super::PyBond>,
        nominal_clean_price_pct: f64,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let as_of = py_to_date(as_of)?;
        let nominal_bond = &nominal_bond.inner;
        let market = &market.inner;
        py.detach(|| {
            self.inner.breakeven_inflation_vs_bond(
                nominal_bond,
                nominal_clean_price_pct,
                market,
                as_of,
            )
        })
        .map_err(core_to_py)
    }
}
