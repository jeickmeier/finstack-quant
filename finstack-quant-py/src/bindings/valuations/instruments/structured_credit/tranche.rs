use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use crate::bindings::repr_support::opt_repr;
use crate::bindings::repr_support::py_bool;
use pyo3::prelude::*;

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::valuations::convert::attributes_from_py;
use crate::errors::core_to_py;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    CoverageTrigger, Tranche,
};
use finstack_quant_valuations::results::structured_credit::TrancheSeniority;

use super::super::macros::py_builder_setters;

use finstack_quant_valuations::instruments::fixed_income::structured_credit::TrancheBuilder;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "Tranche",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyTranche {
    /// Inner canonical Rust tranche.
    pub(crate) inner: Tranche,
}

#[pymethods]
impl PyTranche {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.builder")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn builder() -> PyTrancheBuilder {
        PyTrancheBuilder {
            inner: Some(Tranche::builder()),
            attach_pct: None,
            detach_pct: None,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.rating")]
    #[getter]
    fn rating(&self) -> PyResult<Option<String>> {
        self.inner.rating.as_ref().map(label).transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.coupon")]
    #[getter]
    fn coupon<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.coupon)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.maturity")]
    #[getter]
    fn maturity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.maturity)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.oc_trigger")]
    #[getter]
    fn oc_trigger<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .oc_trigger
            .as_ref()
            .map(|trigger| crate::bindings::json_bridge::serde_to_py(py, trigger))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.ic_trigger")]
    #[getter]
    fn ic_trigger<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .ic_trigger
            .as_ref()
            .map(|trigger| crate::bindings::json_bridge::serde_to_py(py, trigger))
            .transpose()
    }

    fn __repr__(&self) -> String {
        format!(
            "Tranche(id='{}', seniority='{}', attach_pct={}, detach_pct={}, original_balance={}, maturity='{}', pik_enabled={})",
            self.inner.id.as_str(),
            label(&self.inner.seniority).unwrap_or_default(),
            opt_repr(self.inner.attach_pct),
            opt_repr(self.inner.detach_pct),
            self.inner.original_balance.amount(),
            self.inner.maturity,
            py_bool(self.inner.pik_enabled),
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyTranche,
    Tranche,
    "Tranche",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche",
    to_dict
);

crate::bindings::macros::py_getters!(PyTranche |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.id")]
    id -> String = s.inner.id.to_string();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.attach_pct")]
    attach_pct -> Option<f64> = s.inner.attach_pct;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.detach_pct")]
    detach_pct -> Option<f64> = s.inner.detach_pct;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.seniority")]
    seniority -> PyResult<String> = label(&s.inner.seniority);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.original_balance")]
    original_balance -> PyMoney = PyMoney::from_inner(s.inner.original_balance);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.current_balance")]
    current_balance -> PyMoney = PyMoney::from_inner(s.inner.current_balance);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.frequency")]
    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.day_count")]
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.deferred_interest")]
    deferred_interest -> PyMoney = PyMoney::from_inner(s.inner.deferred_interest);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.pik_enabled")]
    pik_enabled -> bool = s.inner.pik_enabled;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.non_deferrable")]
    non_deferrable -> Option<bool> = s.inner.non_deferrable;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.is_non_deferrable")]
    is_non_deferrable -> bool = s.inner.is_non_deferrable();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.payment_priority")]
    payment_priority -> u32 = s.inner.payment_priority;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "Tranche.attributes")]
    attributes -> crate::bindings::core::types::PyAttributes =
        crate::bindings::core::types::PyAttributes::from_inner(s.inner.attributes.clone());
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "TrancheBuilder")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "TrancheBuilder",
    skip_from_py_object
)]
pub struct PyTrancheBuilder {
    inner: Option<TrancheBuilder>,
    attach_pct: Option<f64>,
    detach_pct: Option<f64>,
}

#[pymethods]
impl PyTrancheBuilder {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "TrancheBuilder.attach_pct")]
    fn attach_pct<'py>(mut slf: PyRefMut<'py, Self>, value: f64) -> PyResult<PyRefMut<'py, Self>> {
        let b = crate::bindings::valuations::convert::take_builder(&mut slf.inner)?;
        slf.inner = Some(b.attach_pct(value));
        slf.attach_pct = Some(value);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "TrancheBuilder.detach_pct")]
    fn detach_pct<'py>(mut slf: PyRefMut<'py, Self>, value: f64) -> PyResult<PyRefMut<'py, Self>> {
        let b = crate::bindings::valuations::convert::take_builder(&mut slf.inner)?;
        slf.inner = Some(b.detach_pct(value));
        slf.detach_pct = Some(value);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche", "TrancheBuilder.build")]
    #[pyo3(text_signature = "($self)")]
    fn build(mut slf: PyRefMut<'_, Self>) -> PyResult<PyTranche> {
        let b = crate::bindings::valuations::convert::take_builder(&mut slf.inner)?;
        let inner = b.build().map_err(core_to_py)?;
        Ok(PyTranche { inner })
    }

    fn __repr__(&self) -> String {
        format!(
            "TrancheBuilder(attach_pct={}, detach_pct={}, consumed={})",
            opt_repr(self.attach_pct),
            opt_repr(self.detach_pct),
            py_bool(self.inner.is_none()),
        )
    }
}

py_builder_setters!(
    PyTrancheBuilder("TrancheBuilder", module = "finstack_quant.valuations.instruments._structured_credit.tranche") |slf| {
        id(value: &str) => |b| b.id(value);
        seniority(value: &str) {
            let seniority: TrancheSeniority = parse_label(value, "seniority")?;
        } => |b| b.seniority(seniority);
        balance(value: PyRef<'_, PyMoney>) => |b| b.balance(value.inner);
        coupon(py: Python<'_>, value: &Bound<'_, pyo3::types::PyDict>) {
            let coupon: RateSpec =
                crate::bindings::module_utils::py_to_serde(py, value.as_any(), "coupon")?;
        } => |b| b.coupon(coupon);
        maturity(value: &Bound<'_, PyAny>) {
            let maturity = py_to_date(value)?;
        } => |b| b.maturity(maturity);
        frequency(value: &Bound<'_, PyAny>) {
            let frequency = crate::bindings::core::dates::tenor::extract_tenor(value)?;
        } => |b| b.frequency(frequency);
        day_count(value: &Bound<'_, PyAny>) {
            let day_count = extract_day_count(value)?;
        } => |b| b.day_count(day_count);
        current_balance(value: PyRef<'_, PyMoney>) => |b| b.current_balance(value.inner);
        deferred_interest(value: PyRef<'_, PyMoney>) => |b| b.deferred_interest(value.inner);
        pik_enabled(value: bool) => |b| b.pik_enabled(value);
        non_deferrable(value: bool) => |b| b.non_deferrable(value);
        rating(value: &str) {
            let rating: CreditRating = value.parse().map_err(core_to_py)?;
        } => |b| b.rating(rating);
        oc_trigger(py: Python<'_>, value: &Bound<'_, PyAny>) {
            let trigger: CoverageTrigger =
                crate::bindings::module_utils::py_to_serde(py, value, "oc_trigger")?;
        } => |b| b.oc_trigger(trigger);
        ic_trigger(py: Python<'_>, value: &Bound<'_, PyAny>) {
            let trigger: CoverageTrigger =
                crate::bindings::module_utils::py_to_serde(py, value, "ic_trigger")?;
        } => |b| b.ic_trigger(trigger);
        attributes(value: &Bound<'_, PyAny>) {
            let attributes = attributes_from_py(value)?;
        } => |b| b.attributes(attributes);
    }
);
