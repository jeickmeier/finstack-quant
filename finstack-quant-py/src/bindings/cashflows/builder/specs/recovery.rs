//! Spec-type bindings for `finstack_quant_cashflows::builder`.

use crate::bindings::dataframe_utils::{integer, real, reals};
use crate::bindings::macros::{py_getters, wire_methods};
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
    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.__init__")]
    #[new]
    #[pyo3(text_signature = "(rate, recovery_lag)")]
    fn new(
        #[pyo3(from_py_with = real)] rate: f64,
        #[pyo3(from_py_with = integer)] recovery_lag: u32,
    ) -> PyResult<Self> {
        let inner = RecoveryModelSpec::with_lag(rate, recovery_lag);
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.with_severity_vector")]
    #[pyo3(text_signature = "($self, severity_vector)")]
    fn with_severity_vector(
        &self,
        #[pyo3(from_py_with = reals)] severity_vector: Vec<f64>,
    ) -> PyResult<Self> {
        let inner = self.inner.clone().with_severity_vector(severity_vector);
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.recovery_rate")]
    #[pyo3(text_signature = "($self, seasoning_months)")]
    fn recovery_rate(
        &self,
        #[pyo3(from_py_with = integer)] seasoning_months: u32,
    ) -> PyResult<f64> {
        self.inner
            .recovery_rate(seasoning_months)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.recovery", "RecoveryModelSpec.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }
}

crate::bindings::macros::serde_repr!(PyRecoveryModelSpec, "RecoveryModelSpec");

py_getters!(PyRecoveryModelSpec("RecoveryModelSpec", module = "finstack_quant.cashflows.builder._specs.recovery") |s| {
    rate -> f64 = s.inner.rate;

    recovery_lag -> u32 = s.inner.recovery_lag;

    severity_vector -> Option<Vec<f64>> = s.inner.severity_vector.clone();
});
