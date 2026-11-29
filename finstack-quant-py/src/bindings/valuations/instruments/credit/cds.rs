//! Credit default swap Python wrappers and fluent builder.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::market::conventions::CdsConvention;
use finstack_quant_valuations::market::conventions::CdsValuationConvention;
use finstack_quant_valuations::market::conventions::ids::CdsDocClause;

use super::super::super::convert::{attributes_from_py, dated_money_from_py};
use super::super::legs::{PyPremiumLegSpec, PyProtectionLegSpec};

use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwapBuilder;

py_typed_instrument!(
    PyCreditDefaultSwap("CreditDefaultSwap"),
    finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap,
    PyCreditDefaultSwapBuilder("CreditDefaultSwapBuilder"),
    CreditDefaultSwapBuilder,
    CreditDefaultSwap,
    module = "finstack_quant.valuations.instruments._credit.cds",
    seed =
        finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap::builder(
        ),
    instrument_expiry,
);

#[pymethods]
impl PyCreditDefaultSwap {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds", "CreditDefaultSwap.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap::example()
                .map_err(core_to_py)?,
        })
    }
}

py_instrument_getters!(PyCreditDefaultSwap("CreditDefaultSwap", module = "finstack_quant.valuations.instruments._credit.cds") |s| {
    include_valuation_date_cashflows -> bool = s.inner.include_valuation_date_cashflows;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    side -> PyResult<String> = label(&s.inner.side);

    convention -> PyResult<String> = label(&s.inner.convention);

    premium_leg -> PyPremiumLegSpec = PyPremiumLegSpec { inner: s.inner.premium_leg.clone() };

    protection_leg -> PyProtectionLegSpec =
        PyProtectionLegSpec { inner: s.inner.protection_leg.clone() };

    valuation_convention -> PyResult<String> = label(&s.inner.valuation_convention);

    doc_clause -> PyResult<Option<String>> =
        s.inner.doc_clause.map(|clause| label(&clause)).transpose();

    doc_clause_effective -> PyResult<String> = label(&s.inner.doc_clause_effective());
});

py_builder_setters!(PyCreditDefaultSwapBuilder("CreditDefaultSwapBuilder", module = "finstack_quant.valuations.instruments._credit.cds") |slf| {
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
    convention(value: &str) {
        let convention = parse_label::<CdsConvention>(value, "convention")?;
    } => |b| b.convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    premium_leg(value: PyRef<'_, PyPremiumLegSpec>) {
        let leg = value.inner.clone();
    } => |b| b.premium_leg(leg);
    #[pyo3(text_signature = "($self, value)")]
    protection_leg(value: PyRef<'_, PyProtectionLegSpec>) {
        let leg = value.inner.clone();
    } => |b| b.protection_leg(leg);
    #[pyo3(text_signature = "($self, value)")]
    valuation_convention(value: &str) {
        let convention: CdsValuationConvention = parse_label(value, "valuation_convention")?;
    } => |b| b.valuation_convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    include_valuation_date_cashflows(value: bool) => |b| b.include_valuation_date_cashflows(value);
    #[pyo3(text_signature = "($self, value)")]
    upfront(value: &Bound<'_, PyAny>) {
        let (date, money) = dated_money_from_py(value, "upfront")?;
    } => |b| b.upfront((date, money));
    #[pyo3(text_signature = "($self, value)")]
    doc_clause(value: &str) {
        let clause: CdsDocClause = parse_label(value, "doc_clause")?;
    } => |b| b.doc_clause(clause);
    #[pyo3(text_signature = "($self, value)")]
    protection_effective_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.protection_effective_date(date);
    #[pyo3(text_signature = "($self, value)")]
    margin_spec(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let spec = crate::bindings::margin::types::extract_otc_margin_spec(py, value)?;
    } => |b| b.margin_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyCreditDefaultSwap("CreditDefaultSwap", module = "finstack_quant.valuations.instruments._credit.cds") |s, py, 'py| {
    upfront -> PyResult<Option<(Bound<'py, PyAny>, PyMoney)>> = {
        s.inner
            .upfront
            .map(|(date, money)| Ok((date_to_py(py, date)?, PyMoney::from_inner(money))))
            .transpose()
    };
    protection_effective_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .protection_effective_date
            .map(|d| date_to_py(py, d))
            .transpose()
    };
    protection_start -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.protection_start());
    margin_spec -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .margin_spec
            .as_ref()
            .map(|spec| crate::bindings::json_bridge::serde_to_py(py, spec))
            .transpose()
    };
});
