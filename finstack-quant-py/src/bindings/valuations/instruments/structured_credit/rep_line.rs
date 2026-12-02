use crate::bindings::repr_support::opt_repr;
use pyo3::prelude::*;

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::date_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::RepLine;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.rep_line", "RepLine")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "RepLine",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRepLine {
    /// Inner canonical Rust rep line.
    pub(crate) inner: RepLine,
}

#[pymethods]
impl PyRepLine {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.rep_line", "RepLine.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, id, balance, rate, maturity, seasoning_months, day_count, asset_type, spread_bp=None, forward_curve_id=None, index_floor_bp=None, reset_lag_days=None, cpr=None, cdr=None, recovery_rate=None, contractual_payment=None, amortization_term_months=None, io_months=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: RepLine = crate::bindings::json_bridge::fields_from_py(py, fields, "RepLine")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.rep_line", "RepLine.asset_type")]
    #[getter]
    fn asset_type<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.asset_type)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.rep_line", "RepLine.maturity")]
    #[getter]
    fn maturity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.maturity)
    }

    fn __repr__(&self) -> String {
        format!(
            "RepLine(id='{}', balance={}, currency='{}', rate={}, spread_bp={}, maturity='{}')",
            self.inner.id,
            self.inner.balance.amount(),
            self.inner.balance.currency(),
            self.inner.rate,
            opt_repr(self.inner.spread_bp),
            self.inner.maturity,
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyRepLine,
    RepLine,
    "RepLine",
    module = "finstack_quant.valuations.instruments._structured_credit.rep_line"
);

crate::bindings::macros::py_getters!(PyRepLine("RepLine", module = "finstack_quant.valuations.instruments._structured_credit.rep_line") |s| {
    id -> String = s.inner.id.clone();

    balance -> PyMoney = PyMoney::from_inner(s.inner.balance);

    rate -> f64 = s.inner.rate;

    spread_bp -> Option<f64> = s.inner.spread_bp;

    forward_curve_id -> Option<String> = s.inner.forward_curve_id.clone();

    index_floor_bp -> Option<f64> = s.inner.index_floor_bp;

    reset_lag_days -> Option<i32> = s.inner.reset_lag_days;

    contractual_payment -> Option<PyMoney> = s.inner.contractual_payment.map(PyMoney::from_inner);

    amortization_term_months -> Option<u32> = s.inner.amortization_term_months;

    io_months -> Option<u32> = s.inner.io_months;

    seasoning_months -> u32 = s.inner.seasoning_months;

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    cpr -> Option<f64> = s.inner.cpr;

    cdr -> Option<f64> = s.inner.cdr;

    recovery_rate -> Option<f64> = s.inner.recovery_rate;
});
