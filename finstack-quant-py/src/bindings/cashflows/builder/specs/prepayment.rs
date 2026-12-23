//! Spec-type bindings for `finstack_quant_cashflows::builder`.

use crate::bindings::dataframe_utils::{integer, real, reals};
use crate::bindings::macros::wire_methods;
use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use pyo3::prelude::*;

use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec")]
#[pyclass(
    name = "PrepaymentModelSpec",
    module = "finstack_quant.cashflows.builder",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyPrepaymentModelSpec {
    /// Inner prepayment model.
    pub(crate) inner: PrepaymentModelSpec,
}

wire_methods!(
    PyPrepaymentModelSpec,
    PrepaymentModelSpec,
    "PrepaymentModelSpec",
    module = "finstack_quant.cashflows.builder._specs.prepayment",
    validate
);

impl PyPrepaymentModelSpec {
    fn checked(model: finstack_quant_core::Result<PrepaymentModelSpec>) -> PyResult<Self> {
        model.map(|inner| Self { inner }).map_err(core_to_py)
    }
}

#[pymethods]
impl PyPrepaymentModelSpec {
    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec.constant_cpr")]
    #[staticmethod]
    #[pyo3(text_signature = "(cpr)")]
    fn constant_cpr(#[pyo3(from_py_with = real)] cpr: f64) -> PyResult<Self> {
        Self::checked(PrepaymentModelSpec::constant_cpr(cpr))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec.psa")]
    #[staticmethod]
    #[pyo3(text_signature = "(speed_multiplier)")]
    fn psa(#[pyo3(from_py_with = real)] speed_multiplier: f64) -> PyResult<Self> {
        Self::checked(PrepaymentModelSpec::psa(speed_multiplier))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec.cmbs_with_lockout")]
    #[staticmethod]
    #[pyo3(text_signature = "(lockout_months, post_lockout_cpr)")]
    fn cmbs_with_lockout(
        #[pyo3(from_py_with = integer)] lockout_months: u32,
        #[pyo3(from_py_with = real)] post_lockout_cpr: f64,
    ) -> PyResult<Self> {
        Self::checked(PrepaymentModelSpec::cmbs_with_lockout(
            lockout_months,
            post_lockout_cpr,
        ))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec.abs")]
    #[staticmethod]
    #[pyo3(text_signature = "(speed)")]
    fn abs(#[pyo3(from_py_with = real)] speed: f64) -> PyResult<Self> {
        Self::checked(PrepaymentModelSpec::abs(speed))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec.vector")]
    #[staticmethod]
    #[pyo3(text_signature = "(monthly_cpr)")]
    fn vector(#[pyo3(from_py_with = reals)] monthly_cpr: Vec<f64>) -> PyResult<Self> {
        Self::checked(PrepaymentModelSpec::vector(monthly_cpr))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.prepayment", "PrepaymentModelSpec.smm")]
    #[pyo3(text_signature = "($self, seasoning_months)")]
    fn smm(&self, #[pyo3(from_py_with = integer)] seasoning_months: u32) -> PyResult<f64> {
        self.inner.smm(seasoning_months).map_err(core_to_py)
    }
}

crate::bindings::macros::serde_repr!(PyPrepaymentModelSpec, "PrepaymentModelSpec");
