//! A fixed-term repurchase agreement with explicit collateral terms.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::extract::label;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::repo::{Repo, RepoBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyRepo("Repo"),
    Repo,
    PyRepoBuilder("RepoBuilder"),
    RepoBuilder,
    Repo,
    module = "finstack_quant.valuations.instruments._repo",
    seed = Repo::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyRepo {
    #[doc = pydoc!("finstack_quant.valuations.instruments._repo", "Repo.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        Repo::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._repo", "Repo.overnight")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, cash_amount, collateral, repo_rate, start_date, calendar_id, discount_curve_id)"
    )]
    fn overnight(
        id: &str,
        cash_amount: &PyMoney,
        collateral: &Bound<'_, PyAny>,
        repo_rate: f64,
        start_date: &Bound<'_, PyAny>,
        calendar_id: &str,
        discount_curve_id: &str,
    ) -> PyResult<Self> {
        let collateral = py_to_serde(collateral.py(), collateral, "collateral")?;
        let start_date = crate::bindings::date_utils::py_to_date(start_date)?;
        Repo::overnight(
            id,
            cash_amount.inner,
            collateral,
            repo_rate,
            start_date,
            calendar_id,
            discount_curve_id,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._repo", "Repo.term")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, cash_amount, collateral, repo_rate, start_date, maturity, discount_curve_id)"
    )]
    fn term(
        id: &str,
        cash_amount: &PyMoney,
        collateral: &Bound<'_, PyAny>,
        repo_rate: f64,
        start_date: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        discount_curve_id: &str,
    ) -> PyResult<Self> {
        let collateral = py_to_serde(collateral.py(), collateral, "collateral")?;
        let start_date = crate::bindings::date_utils::py_to_date(start_date)?;
        let maturity = crate::bindings::date_utils::py_to_date(maturity)?;
        Repo::term(
            id,
            cash_amount.inner,
            collateral,
            repo_rate,
            start_date,
            maturity,
            discount_curve_id,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._repo", "Repo.open")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, cash_amount, collateral, repo_rate, start_date, initial_maturity, discount_curve_id)"
    )]
    fn open(
        id: &str,
        cash_amount: &PyMoney,
        collateral: &Bound<'_, PyAny>,
        repo_rate: f64,
        start_date: &Bound<'_, PyAny>,
        initial_maturity: &Bound<'_, PyAny>,
        discount_curve_id: &str,
    ) -> PyResult<Self> {
        let collateral = py_to_serde(collateral.py(), collateral, "collateral")?;
        let start_date = crate::bindings::date_utils::py_to_date(start_date)?;
        let initial_maturity = crate::bindings::date_utils::py_to_date(initial_maturity)?;
        Repo::open(
            id,
            cash_amount.inner,
            collateral,
            repo_rate,
            start_date,
            initial_maturity,
            discount_curve_id,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }
}

py_instrument_getters!(PyRepo("Repo", module = "finstack_quant.valuations.instruments._repo") |s| {
    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    cash_amount -> PyMoney = PyMoney::from_inner(s.inner.cash_amount);
    haircut -> f64 = s.inner.haircut;
    triparty -> bool = s.inner.triparty;
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);
    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
});

py_builder_setters!(PyRepoBuilder("RepoBuilder", module = "finstack_quant.valuations.instruments._repo") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    cash_amount(value: &PyMoney) {
        let value = value.inner;
    } => |b| b.cash_amount(value);
    collateral(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "collateral")?;
    } => |b| b.collateral(value);
    repo_rate(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.repo_rate(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    haircut(value: f64) => |b| b.haircut(value);
    repo_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "repo_type")?;
    } => |b| b.repo_type(value);
    triparty(value: bool) => |b| b.triparty(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "business_day_convention")?;
    } => |b| b.business_day_convention(value);
    calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.calendar_id_opt(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    margin_spec(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "margin_spec")?;
    } => |b| b.margin_spec_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyRepo("Repo", module = "finstack_quant.valuations.instruments._repo") |s, py, 'py| {
    collateral -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.collateral);
    repo_rate -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.repo_rate);
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    repo_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.repo_type);
    margin_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.margin_spec);
});
