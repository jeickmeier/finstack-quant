//! Copula specification and copula Python handles.

use crate::bindings::macros::{py_getters, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, correlation_to_py};
use pyo3::prelude::*;
use pyo3::types::PyType;

use finstack_quant_models::correlation::{Copula, CopulaSpec};

#[doc = pydoc!("finstack_quant.models.correlation._copula", "CopulaSpec")]
#[pyclass(
    name = "CopulaSpec",
    module = "finstack_quant.models.correlation",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyCopulaSpec {
    /// Inner Rust spec.
    pub(crate) inner: CopulaSpec,
}

impl PyCopulaSpec {
    /// Construct from an existing [`CopulaSpec`].
    pub(crate) fn from_inner(inner: CopulaSpec) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCopulaSpec {
    #[doc = pydoc!("finstack_quant.models.correlation._copula", "CopulaSpec.fingerprint")]
    fn fingerprint(&self) -> PyResult<String> {
        self.inner.fingerprint().map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._copula", "CopulaSpec.gaussian")]
    #[classmethod]
    fn gaussian(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(CopulaSpec::gaussian())
    }

    #[doc = pydoc!("finstack_quant.models.correlation._copula", "CopulaSpec.student_t")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, degrees_of_freedom)")]
    fn student_t(_cls: &Bound<'_, PyType>, degrees_of_freedom: f64) -> PyResult<Self> {
        CopulaSpec::student_t(degrees_of_freedom)
            .map(Self::from_inner)
            .map_err(correlation_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._copula", "CopulaSpec.random_factor_loading")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, loading_vol)")]
    fn random_factor_loading(_cls: &Bound<'_, PyType>, loading_vol: f64) -> PyResult<Self> {
        CopulaSpec::random_factor_loading(loading_vol)
            .map(Self::from_inner)
            .map_err(correlation_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._copula", "CopulaSpec.two_factor_gaussian")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, sector_share)")]
    fn two_factor_gaussian(_cls: &Bound<'_, PyType>, sector_share: f64) -> PyResult<Self> {
        CopulaSpec::two_factor_gaussian(sector_share)
            .map(Self::from_inner)
            .map_err(correlation_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._copula", "CopulaSpec.build")]
    fn build(&self) -> PyResult<PyCopula> {
        self.inner
            .build()
            .map(|inner| PyCopula { inner })
            .map_err(correlation_to_py)
    }
}

crate::bindings::macros::serde_repr!(PyCopulaSpec, "CopulaSpec");

py_getters!(PyCopulaSpec("CopulaSpec", module = "finstack_quant.models.correlation._copula") |s| {
    is_gaussian -> bool = s.inner.is_gaussian();
    is_student_t -> bool = s.inner.is_student_t();
    is_rfl -> bool = s.inner.is_rfl();
    is_two_factor_gaussian -> bool = s.inner.is_two_factor_gaussian();
});

wire_methods!(
    PyCopulaSpec,
    CopulaSpec,
    "CopulaSpec",
    module = "finstack_quant.models.correlation._copula"
);

#[doc = pydoc!("finstack_quant.models.correlation._copula", "Copula")]
#[pyclass(name = "Copula", module = "finstack_quant.models.correlation", frozen)]
pub struct PyCopula {
    /// Validated copula.
    pub(crate) inner: Copula,
}

#[pymethods]
impl PyCopula {
    #[doc = pydoc!("finstack_quant.models.correlation._copula", "Copula.conditional_default_prob")]
    #[pyo3(text_signature = "($self, marginal_pd, factor_realization, correlation)")]
    fn conditional_default_prob(
        &self,
        marginal_pd: f64,
        factor_realization: Vec<f64>,
        correlation: f64,
    ) -> PyResult<f64> {
        self.inner
            .conditional_default_prob(marginal_pd, &factor_realization, correlation)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._copula", "Copula.conditional_default_curve")]
    #[pyo3(text_signature = "($self, marginal_pd, factor_values, other_factors, correlation)")]
    fn conditional_default_curve(
        &self,
        marginal_pd: f64,
        factor_values: Vec<f64>,
        other_factors: Vec<f64>,
        correlation: f64,
    ) -> PyResult<Vec<f64>> {
        self.inner
            .conditional_default_curve(marginal_pd, &factor_values, &other_factors, correlation)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._copula", "Copula.tail_dependence")]
    #[pyo3(text_signature = "($self, correlation)")]
    fn tail_dependence(&self, correlation: f64) -> PyResult<f64> {
        self.inner.tail_dependence(correlation).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!("Copula('{}')", self.inner.model_name())
    }
}

py_getters!(PyCopula("Copula", module = "finstack_quant.models.correlation._copula") |s| {
    num_factors -> usize = s.inner.num_factors();
    model_name -> &'static str = s.inner.model_name();
});
