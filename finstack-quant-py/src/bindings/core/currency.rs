//! Python bindings for [`finstack_quant_core::currency::Currency`].

use std::str::FromStr;

use crate::bindings::macros::{typed_or_label, wire_methods};
use finstack_quant_core::currency::Currency;
use pyo3::IntoPyObjectExt;
use pyo3::basic::CompareOp;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule, PyType};
use strum::IntoEnumIterator;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.currency", "Currency")]
#[pyclass(
    name = "Currency",
    module = "finstack_quant.core.currency",
    frozen,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyCurrency {
    /// Inner ISO-4217 currency value.
    pub(crate) inner: Currency,
}

impl PyCurrency {
    /// Build a [`PyCurrency`] from an existing [`Currency`].
    pub(crate) const fn from_inner(inner: Currency) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCurrency {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.currency", "Currency.__init__")]
    #[new]
    #[pyo3(text_signature = "(code)")]
    fn ctor(code: &str) -> PyResult<Self> {
        Currency::from_str(code)
            .map(Self::from_inner)
            .map_err(crate::errors::core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.currency", "Currency.from_numeric")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, code)")]
    fn from_numeric(_cls: &Bound<'_, PyType>, code: u16) -> PyResult<Self> {
        Currency::try_from(code)
            .map(Self::from_inner)
            .map_err(crate::errors::core_to_py)
    }

    fn __repr__(&self) -> String {
        format!("Currency('{}')", self.inner)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __hash__(&self) -> isize {
        self.inner
            .code()
            .bytes()
            .fold(0_isize, |hash, byte| hash * 256 + isize::from(byte))
    }

    fn __richcmp__(
        &self,
        other: Bound<'_, PyAny>,
        op: CompareOp,
        py: Python<'_>,
    ) -> PyResult<Py<PyAny>> {
        if let Ok(r) = other.extract::<PyRef<'_, PyCurrency>>() {
            let ord = self.inner.cmp(&r.inner);
            return op.matches(ord).into_py_any(py);
        }
        Ok(py.NotImplemented())
    }
}

crate::bindings::macros::py_getters!(PyCurrency |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.currency", "Currency.numeric")]
    numeric -> u16 = s.inner.numeric();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.currency", "Currency.decimals")]
    decimals -> u8 = s.inner.decimals();
});

wire_methods!(
    PyCurrency,
    Currency,
    "Currency",
    module = "finstack_quant.core.currency"
);

typed_or_label!(
    pub(crate) fn extract_currency -> Currency,
    PyCurrency,
    "Currency or str currency code",
    |label| Currency::from_str(label).map_err(crate::errors::core_to_py)
);

/// Build the `finstack_quant.core.currency` submodule and register [`PyCurrency`].
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "currency")?;
    module.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.currency", "__module__"),
    )?;

    module.add_class::<PyCurrency>()?;

    let mut export_names: Vec<String> = vec!["Currency".to_string()];
    for ccy in Currency::iter() {
        let code = ccy.to_string();
        let value = Py::new(py, PyCurrency::from_inner(ccy))?;
        module.add(&code, value)?;
        export_names.push(code);
    }

    let mut name_refs: Vec<&str> = export_names.iter().map(|s| s.as_str()).collect();
    name_refs.sort_unstable();
    let all = PyList::new(py, &name_refs)?;
    module.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &module)?;

    Ok(())
}
