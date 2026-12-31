//! Spec-type bindings for `finstack_quant_cashflows::builder`.

use crate::bindings::dataframe_utils::{integer, real, reals};
use crate::bindings::macros::wire_methods;
use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::RecoveryModelSpec;
use pyo3::prelude::*;

use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec")]
#[pyclass(
    name = "RecoveryModelSpec",
    module = "finstack_quant.cashflows.builder",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyRecoveryModelSpec {
    /// Inner recovery model.
    pub(crate) inner: RecoveryModelSpec,
}

wire_methods!(
    PyRecoveryModelSpec,
    RecoveryModelSpec,
    "RecoveryModelSpec",
    module = "finstack_quant.cashflows.builder._specs.recovery",
    validate
);

#[pymethods]
impl PyRecoveryModelSpec {
    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.constant")]
    #[staticmethod]
    fn constant(
        #[pyo3(from_py_with = real)] rate: f64,
        #[pyo3(from_py_with = integer)] lag_months: u32,
    ) -> PyResult<Self> {
        RecoveryModelSpec::constant(rate, lag_months)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.vector")]
    #[staticmethod]
    fn vector(
        #[pyo3(from_py_with = reals)] severity_by_month: Vec<f64>,
        #[pyo3(from_py_with = integer)] lag_months: u32,
    ) -> PyResult<Self> {
        RecoveryModelSpec::vector(severity_by_month, lag_months)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.get_rate")]
    fn get_rate(&self, #[pyo3(from_py_with = integer)] default_month: u32) -> PyResult<f64> {
        self.inner.get_rate(default_month).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.get_severity")]
    fn get_severity(&self, #[pyo3(from_py_with = integer)] default_month: u32) -> PyResult<f64> {
        self.inner.get_severity(default_month).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.get_lag_months")]
    fn get_lag_months(&self) -> u32 {
        self.inner.get_lag_months()
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }
}

crate::bindings::macros::serde_repr!(PyRecoveryModelSpec, "RecoveryModelSpec");
