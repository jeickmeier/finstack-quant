//! Python bindings for portfolio performance measurement.
//!
//! The functions accept JSON inputs matching the Rust `serde` shapes and
//! delegate all calculations to `finstack_quant_portfolio::performance`.
//! `twrr_linked` returns a typed wrapper; `to_json` provides its canonical
//! JSON wire string.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule, PyString, PyTuple};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::serde_object_to_single_row_arrow_table;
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
        serde_object_to_single_row_arrow_table(
            &self.inner,
            &[
                ("cumulative", "float64"),
                ("annualised", "float64"),
                ("is_annualised", "bool"),
                ("num_periods", "int64"),
            ],
        )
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

    let pairs = if is_pandas_series(cashflows)? {
        Some(extract_indexed_table_rows(
            cashflows,
            "cashflows",
            py_to_date,
        )?)
    } else if is_pandas_dataframe(cashflows)?
        && !cashflows.getattr("columns")?.contains("date")?
        && cashflows.getattr("columns")?.contains("amount")?
    {
        Some(extract_indexed_table_rows(
            &cashflows.get_item("amount")?,
            "amount",
            py_to_date,
        )?)
    } else {
        extract_dated_pairs(cashflows)?
    };
    let flows: Vec<DatedCashflow> = match pairs {
        Some(pairs) => pairs
            .into_iter()
            .map(|(date, amount)| DatedCashflow { date, amount })
            .collect(),
        None => extract_records(py, cashflows, "cashflows")?,
    };
    py.detach(move || finstack_quant_portfolio::performance::mwr_xirr(&flows).map_err(core_to_py))
}

/// Interpret a sequence of ``(date, amount)`` 2-tuples.
///
/// A tuple as the first item selects the pair format. Propagate errors for
/// malformed pairs instead of retrying them as records.
fn extract_dated_pairs(
    obj: &Bound<'_, PyAny>,
) -> PyResult<Option<Vec<(finstack_quant_core::dates::Date, f64)>>> {
    if obj.is_instance_of::<PyString>()
        || obj.hasattr("columns")?
        || !(obj.hasattr("__iter__")? || obj.hasattr("__getitem__")?)
    {
        return Ok(None);
    }
    let mut iter = obj.try_iter()?;
    let Some(first) = iter.next().transpose()? else {
        return Ok(Some(Vec::new()));
    };
    if !first.is_instance_of::<PyTuple>() {
        return Ok(None);
    }
    std::iter::once(Ok(first))
        .chain(iter)
        .map(|item| {
            let (date, amount) = item?.extract::<(Bound<'_, PyAny>, f64)>()?;
            Ok((crate::bindings::date_utils::py_to_date(&date)?, amount))
        })
        .collect::<PyResult<Vec<_>>>()
        .map(Some)
}

/// Register performance measurement functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyLinkedReturn>()?;
    m.add_function(wrap_pyfunction!(twrr_modified_dietz, m)?)?;
    m.add_function(wrap_pyfunction!(twrr_linked, m)?)?;
    m.add_function(wrap_pyfunction!(mwr_xirr, m)?)?;
    Ok(())
}
