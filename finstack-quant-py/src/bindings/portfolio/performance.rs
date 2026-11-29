//! Python bindings for portfolio performance measurement.
//!
//! The functions accept JSON inputs matching the Rust `serde` shapes and
//! delegate all calculations to `finstack_quant_portfolio::performance`.
//! `twrr_linked` returns a typed wrapper; `to_json` provides its canonical
//! JSON wire string.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PyModule, PyString, PyTuple};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::tabular_methods;
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "LinkedReturn")]
#[pyclass(
    name = "LinkedReturn",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyLinkedReturn {
    pub(crate) inner: finstack_quant_portfolio::performance::LinkedReturn,
}

crate::bindings::macros::wire_methods!(
    PyLinkedReturn,
    finstack_quant_portfolio::performance::LinkedReturn,
    "LinkedReturn",
    module = "finstack_quant.portfolio._performance"
);

#[pymethods]
impl PyLinkedReturn {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "LinkedReturn.cumulative")]
    #[getter]
    fn cumulative(&self) -> f64 {
        self.inner.cumulative
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "LinkedReturn.annualised")]
    #[getter]
    fn annualised(&self) -> f64 {
        self.inner.annualised
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "LinkedReturn.is_annualised")]
    #[getter]
    fn is_annualised(&self) -> bool {
        self.inner.is_annualised
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "LinkedReturn.num_periods")]
    #[getter]
    fn num_periods(&self) -> usize {
        self.inner.num_periods
    }

    fn __repr__(&self) -> String {
        format!(
            "LinkedReturn(cumulative={}, annualised={}, is_annualised={}, num_periods={})",
            self.inner.cumulative,
            self.inner.annualised,
            self.inner.is_annualised,
            self.inner.num_periods,
        )
    }
}

impl PyLinkedReturn {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyLinkedReturn,
    "LinkedReturn",
    module = "finstack_quant.portfolio._performance"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "twrr_modified_dietz")]
#[pyfunction]
#[pyo3(text_signature = "(period)")]
fn twrr_modified_dietz(py: Python<'_>, period: &Bound<'_, PyAny>) -> PyResult<f64> {
    let period = extract_records(py, period, "period")?;
    py.detach(move || {
        finstack_quant_portfolio::performance::twrr_modified_dietz(&period).map_err(core_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "twrr_linked")]
#[pyfunction]
#[pyo3(text_signature = "(returns, horizon_years)")]
fn twrr_linked(
    py: Python<'_>,
    returns: &Bound<'_, PyAny>,
    horizon_years: f64,
) -> PyResult<PyLinkedReturn> {
    let returns: Vec<f64> = if crate::bindings::dataframe_utils::is_dataframe_like(returns)? {
        let Some((flat, _nrows, ncols)) =
            crate::bindings::dataframe_utils::extract_2d_f64(returns, "returns")?
        else {
            return Err(crate::errors::value_error(
                "returns DataFrame could not be extracted as float64 values",
            ));
        };
        if ncols != 1 {
            return Err(crate::errors::value_error(format!(
                "twrr_linked expects a single-column DataFrame of returns, got {ncols} columns"
            )));
        }
        flat
    } else {
        crate::bindings::dataframe_utils::extract_f64_vec(returns, "returns")?
    };
    Ok(PyLinkedReturn {
        inner: py.detach(move || {
            finstack_quant_portfolio::performance::twrr_linked(&returns, horizon_years)
                .map_err(core_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._performance", "mwr_xirr")]
#[pyfunction]
#[pyo3(text_signature = "(cashflows)")]
fn mwr_xirr(py: Python<'_>, cashflows: &Bound<'_, PyAny>) -> PyResult<f64> {
    use crate::bindings::dataframe_utils::{
        extract_indexed_table_rows, is_pandas_dataframe, is_pandas_series,
    };
    use crate::bindings::date_utils::py_to_date;
    use finstack_quant_portfolio::performance::DatedCashflow;

    let flows: Vec<DatedCashflow> = if is_pandas_series(cashflows)? {
        extract_indexed_table_rows(cashflows, "cashflows", py_to_date)?
            .into_iter()
            .map(|(date, amount)| DatedCashflow { date, amount })
            .collect()
    } else if is_pandas_dataframe(cashflows)?
        && !cashflows.getattr("columns")?.contains("date")?
        && cashflows.getattr("columns")?.contains("amount")?
    {
        extract_indexed_table_rows(&cashflows.get_item("amount")?, "amount", py_to_date)?
            .into_iter()
            .map(|(date, amount)| DatedCashflow { date, amount })
            .collect()
    } else {
        extract_dated_cashflows(py, cashflows)?
    };
    py.detach(move || finstack_quant_portfolio::performance::mwr_xirr(&flows).map_err(core_to_py))
}

/// Extract dated cashflows from ``(date, amount)`` 2-tuples or canonical records.
///
/// Materializes non-DataFrame iterables once so a single-pass generator of
/// dicts is never truncated when checking whether the first item is a tuple.
fn extract_dated_cashflows(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
) -> PyResult<Vec<finstack_quant_portfolio::performance::DatedCashflow>> {
    use crate::bindings::dataframe_utils::extract_real_f64;
    use finstack_quant_portfolio::performance::DatedCashflow;

    if obj.is_instance_of::<PyString>()
        || obj.is_instance_of::<PyDict>()
        || obj.hasattr("columns")?
        || !(obj.hasattr("__iter__")? || obj.hasattr("__getitem__")?)
    {
        return extract_records(py, obj, "cashflows");
    }
    let items: Vec<Bound<'_, PyAny>> = obj.try_iter()?.collect::<PyResult<_>>()?;
    let Some(first) = items.first() else {
        return Ok(Vec::new());
    };
    if !first.is_instance_of::<PyTuple>() {
        let materialized = PyList::new(py, items)?;
        return extract_records(py, materialized.as_any(), "cashflows");
    }
    items
        .iter()
        .map(|item| {
            let (date, amount) = item.extract::<(Bound<'_, PyAny>, Bound<'_, PyAny>)>()?;
            Ok(DatedCashflow {
                date: crate::bindings::date_utils::py_to_date(&date)?,
                amount: extract_real_f64(&amount, "amount")?,
            })
        })
        .collect()
}

/// Register performance measurement functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyLinkedReturn>()?;
    m.add_function(wrap_pyfunction!(twrr_modified_dietz, m)?)?;
    m.add_function(wrap_pyfunction!(twrr_linked, m)?)?;
    m.add_function(wrap_pyfunction!(mwr_xirr, m)?)?;
    Ok(())
}
