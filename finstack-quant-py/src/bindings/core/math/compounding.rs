//! Compounding convention wrapper and extractor for `finstack_quant_core::math::Compounding`.

use std::num::NonZeroU32;

use crate::bindings::dataframe_utils::{integer, real};
use crate::bindings::macros::{typed_or_label, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_core::math::Compounding;
use pyo3::prelude::*;
use pyo3::types::PyType;

#[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding")]
#[pyclass(
    name = "Compounding",
    module = "finstack_quant.core.math",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyCompounding {
    pub(crate) inner: Compounding,
}

impl PyCompounding {
    /// Wrap a Rust [`Compounding`] value.
    pub(crate) const fn from_inner(inner: Compounding) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCompounding,
    Compounding,
    "Compounding",
    module = "finstack_quant.core.math._compounding"
);

#[pymethods]
impl PyCompounding {
    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.__init__")]
    #[new]
    fn new(label: &str) -> PyResult<Self> {
        Ok(Self {
            inner: label.parse().map_err(core_to_py)?,
        })
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.simple")]
    #[classmethod]
    fn simple(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Compounding::Simple)
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.continuous")]
    #[classmethod]
    fn continuous(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Compounding::Continuous)
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.annual")]
    #[classmethod]
    fn annual(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Compounding::Periodic(NonZeroU32::MIN))
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.semi_annual")]
    #[classmethod]
    fn semi_annual(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Compounding::SEMI_ANNUAL)
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.quarterly")]
    #[classmethod]
    fn quarterly(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Compounding::QUARTERLY)
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.monthly")]
    #[classmethod]
    fn monthly(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Compounding::MONTHLY)
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.periodic")]
    #[classmethod]
    fn periodic(
        _cls: &Bound<'_, PyType>,
        #[pyo3(from_py_with = integer)] periods_per_year: u32,
    ) -> PyResult<Self> {
        let count = NonZeroU32::new(periods_per_year).ok_or_else(|| {
            value_error("compounding periods_per_year must be a strictly positive integer")
        })?;
        Ok(Self::from_inner(Compounding::Periodic(count)))
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.df_from_rate")]
    #[pyo3(text_signature = "($self, rate, t)")]
    fn df_from_rate(
        &self,
        #[pyo3(from_py_with = real)] rate: f64,
        #[pyo3(from_py_with = real)] t: f64,
    ) -> PyResult<f64> {
        self.inner.df_from_rate(rate, t).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.rate_from_df")]
    #[pyo3(text_signature = "($self, df, t)")]
    fn rate_from_df(
        &self,
        #[pyo3(from_py_with = real)] df: f64,
        #[pyo3(from_py_with = real)] t: f64,
    ) -> PyResult<f64> {
        self.inner.rate_from_df(df, t).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.math._compounding", "Compounding.convert_rate")]
    #[pyo3(text_signature = "($self, rate, t, to)")]
    fn convert_rate(
        &self,
        #[pyo3(from_py_with = real)] rate: f64,
        #[pyo3(from_py_with = real)] t: f64,
        to: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        self.inner
            .convert_rate(rate, t, &extract_compounding(to)?)
            .map_err(core_to_py)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        match self.inner {
            Compounding::Simple => "Compounding.simple()".to_owned(),
            Compounding::Continuous => "Compounding.continuous()".to_owned(),
            Compounding::Periodic(n) => match n.get() {
                1 => "Compounding.annual()".to_owned(),
                2 => "Compounding.semi_annual()".to_owned(),
                4 => "Compounding.quarterly()".to_owned(),
                12 => "Compounding.monthly()".to_owned(),
                k => format!("Compounding.periodic({k})"),
            },
        }
    }
}

typed_or_label!(
    pub(crate) fn extract_compounding -> Compounding,
    PyCompounding,
    "Compounding or canonical string",
    |label| label.parse().map_err(core_to_py)
);
