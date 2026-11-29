//! Inputs for the canonical standard-deal constructor.
use super::{PyAssetPool, PyTrancheStructure};
use crate::bindings::date_utils::date_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StandardDealParams;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "StandardDealParams",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyStandardDealParams {
    /// Canonical Rust inputs.
    pub(crate) inner: StandardDealParams,
}

crate::bindings::macros::serde_repr!(PyStandardDealParams, "StandardDealParams");
crate::bindings::macros::wire_methods!(
    PyStandardDealParams,
    StandardDealParams,
    "StandardDealParams",
    module = "finstack_quant.valuations.instruments._structured_credit.standard_deal_params"
);
#[pymethods]
impl PyStandardDealParams {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.to_dict")]
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, id, pool, tranches, closing_date, maturity, discount_curve_id, calendar_id=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: StandardDealParams =
            crate::bindings::module_utils::fields_from_py(py, fields, "StandardDealParams")?;
        Ok(Self { inner })
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.closing_date")]
    #[getter]
    fn closing_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.closing_date)
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.maturity")]
    #[getter]
    fn maturity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.maturity)
    }
}

crate::bindings::macros::py_getters!(PyStandardDealParams |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.id")]
    id -> String = s.inner.id.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.pool")]
    pool -> PyAssetPool = PyAssetPool {
            inner: s.inner.pool.clone(),
        };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.tranches")]
    tranches -> PyTrancheStructure = PyTrancheStructure {
            inner: s.inner.tranches.clone(),
        };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.discount_curve_id")]
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.standard_deal_params", "StandardDealParams.calendar_id")]
    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);
});
