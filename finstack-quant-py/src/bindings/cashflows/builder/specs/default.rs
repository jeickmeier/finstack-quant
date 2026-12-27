//! Spec-type bindings for `finstack_quant_cashflows::builder`.

use crate::bindings::dataframe_utils::{integer, real, reals};
use crate::bindings::macros::{plot_accessor, wire_methods};
use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::DefaultModelSpec;
use pyo3::prelude::*;

use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec")]
#[pyclass(
    name = "DefaultModelSpec",
    module = "finstack_quant.cashflows.builder",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyDefaultModelSpec {
    /// Inner default model.
    pub(crate) inner: DefaultModelSpec,
}

plot_accessor!(
    PyDefaultModelSpec,
    "DefaultModelSpec",
    module = "finstack_quant.cashflows.builder._specs.default"
);

wire_methods!(
    PyDefaultModelSpec,
    DefaultModelSpec,
    "DefaultModelSpec",
    module = "finstack_quant.cashflows.builder._specs.default",
    validate
);

impl PyDefaultModelSpec {
    fn checked(model: finstack_quant_core::Result<DefaultModelSpec>) -> PyResult<Self> {
        model.map(|inner| Self { inner }).map_err(core_to_py)
    }
}

#[pymethods]
impl PyDefaultModelSpec {
    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.constant_cdr")]
    #[staticmethod]
    #[pyo3(text_signature = "(cdr)")]
    fn constant_cdr(#[pyo3(from_py_with = real)] cdr: f64) -> PyResult<Self> {
        Self::checked(DefaultModelSpec::constant_cdr(cdr))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.sda")]
    #[staticmethod]
    #[pyo3(text_signature = "(speed_multiplier)")]
    fn sda(#[pyo3(from_py_with = real)] speed_multiplier: f64) -> PyResult<Self> {
        Self::checked(DefaultModelSpec::sda(speed_multiplier))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.vector")]
    #[staticmethod]
    #[pyo3(text_signature = "(monthly_cdr)")]
    fn vector(#[pyo3(from_py_with = reals)] monthly_cdr: Vec<f64>) -> PyResult<Self> {
        Self::checked(DefaultModelSpec::vector(monthly_cdr))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.cumulative_loss")]
    #[staticmethod]
    #[pyo3(text_signature = "(cumulative_net_loss_pct, severity)")]
    fn cumulative_loss(
        #[pyo3(from_py_with = reals)] cumulative_net_loss_pct: Vec<f64>,
        #[pyo3(from_py_with = real)] severity: f64,
    ) -> PyResult<Self> {
        Self::checked(DefaultModelSpec::cumulative_loss(
            cumulative_net_loss_pct,
            severity,
        ))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.timing")]
    #[staticmethod]
    #[pyo3(text_signature = "(cumulative_default_rate, annual_weights)")]
    fn timing(
        #[pyo3(from_py_with = real)] cumulative_default_rate: f64,
        #[pyo3(from_py_with = reals)] annual_weights: Vec<f64>,
    ) -> PyResult<Self> {
        Self::checked(DefaultModelSpec::timing(
            cumulative_default_rate,
            annual_weights,
        ))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.mdr")]
    #[pyo3(text_signature = "($self, seasoning_months)")]
    fn mdr(&self, #[pyo3(from_py_with = integer)] seasoning_months: u32) -> PyResult<f64> {
        self.inner.mdr(seasoning_months).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.mdr_with_survival")]
    #[pyo3(text_signature = "($self, seasoning_months, surviving_balance_fraction)")]
    fn mdr_with_survival(
        &self,
        #[pyo3(from_py_with = integer)] seasoning_months: u32,
        #[pyo3(from_py_with = real)] surviving_balance_fraction: f64,
    ) -> PyResult<f64> {
        self.inner
            .mdr_with_survival(seasoning_months, surviving_balance_fraction)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.default", "DefaultModelSpec.cumulative_default_fraction")]
    #[pyo3(text_signature = "($self, seasoning_months)")]
    fn cumulative_default_fraction(
        &self,
        #[pyo3(from_py_with = integer)] seasoning_months: u32,
    ) -> PyResult<Option<f64>> {
        self.inner
            .cumulative_default_fraction(seasoning_months)
            .map_err(core_to_py)
    }
}

crate::bindings::macros::serde_repr!(PyDefaultModelSpec, "DefaultModelSpec");
