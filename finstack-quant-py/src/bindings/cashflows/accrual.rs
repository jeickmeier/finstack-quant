//! Python bindings for `finstack_quant_cashflows::accrual`.

use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest as rust_accrued_interest};
use finstack_quant_core::dates::Date;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule, PyType};

use crate::bindings::cashflows::builder::schedule::PyCashFlowSchedule;
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::plot_accessor;
use crate::errors::core_to_py;

fn dates(values: Vec<Option<Bound<'_, PyAny>>>) -> PyResult<Vec<Option<Date>>> {
    values
        .into_iter()
        .map(|value| value.as_ref().map(py_to_date).transpose())
        .collect()
}

#[doc = pydoc!("finstack_quant.cashflows.accrual", "AccrualIndex")]
#[pyclass(
    name = "AccrualIndex",
    module = "finstack_quant.cashflows.accrual",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyAccrualIndex {
    /// Inner prebuilt accrual state.
    pub(crate) inner: AccrualIndex,
}

#[pymethods]
impl PyAccrualIndex {
    #[doc = pydoc!("finstack_quant.cashflows.accrual", "AccrualIndex.build")]
    #[classmethod]
    fn build(
        _cls: &Bound<'_, PyType>,
        py: Python<'_>,
        schedule: PyRef<'_, PyCashFlowSchedule>,
        currency: &Bound<'_, PyAny>,
        first_ex_dates: Vec<Option<Bound<'_, PyAny>>>,
    ) -> PyResult<Self> {
        let schedule = schedule.inner.clone();
        let currency = extract_currency(currency)?;
        let first_ex_dates = dates(first_ex_dates)?;
        py.detach(move || AccrualIndex::build(&schedule, currency, &first_ex_dates))
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.accrual", "AccrualIndex.get_currency")]
    #[pyo3(text_signature = "($self)")]
    fn get_currency(&self) -> String {
        self.inner.get_currency().to_string()
    }

    #[doc = pydoc!("finstack_quant.cashflows.accrual", "AccrualIndex.get_accrued")]
    #[pyo3(text_signature = "($self, as_of)")]
    fn get_accrued(&self, as_of: &Bound<'_, PyAny>) -> PyResult<PyMoney> {
        self.inner
            .get_accrued(py_to_date(as_of)?)
            .map(PyMoney::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.accrual", "AccrualIndex.get_accrued_after_payments")]
    fn get_accrued_after_payments(
        &self,
        as_of: &Bound<'_, PyAny>,
        paid_through: &Bound<'_, PyAny>,
    ) -> PyResult<PyMoney> {
        self.inner
            .get_accrued_after_payments(py_to_date(as_of)?, py_to_date(paid_through)?)
            .map(PyMoney::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!("AccrualIndex(currency='{}')", self.inner.get_currency())
    }
}

plot_accessor!(
    PyAccrualIndex,
    "AccrualIndex",
    module = "finstack_quant.cashflows.accrual"
);

#[doc = pydoc!("finstack_quant.cashflows.accrual", "accrued_interest")]
#[pyfunction]
fn accrued_interest(
    py: Python<'_>,
    schedule: PyRef<'_, PyCashFlowSchedule>,
    as_of: &Bound<'_, PyAny>,
    currency: &Bound<'_, PyAny>,
    first_ex_dates: Vec<Option<Bound<'_, PyAny>>>,
) -> PyResult<PyMoney> {
    let as_of = py_to_date(as_of)?;
    let schedule = schedule.inner.clone();
    let currency = extract_currency(currency)?;
    let first_ex_dates = dates(first_ex_dates)?;
    py.detach(move || rust_accrued_interest(&schedule, as_of, currency, &first_ex_dates))
        .map(PyMoney::from_inner)
        .map_err(core_to_py)
}

/// Register the `finstack_quant.cashflows.accrual` submodule.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "accrual")?;
    module.setattr(
        "__doc__",
        pydoc!("finstack_quant.cashflows.accrual", "__module__"),
    )?;
    module.add_class::<PyAccrualIndex>()?;
    module.add_function(wrap_pyfunction!(accrued_interest, &module)?)?;

    let all = PyList::new(py, ["AccrualIndex", "accrued_interest"])?;
    module.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &module)?;
    Ok(())
}
