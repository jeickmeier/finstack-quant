//! Typed bond workout ladder (`BondWorkoutLadder`, `BondWorkoutRow`).

use crate::bindings::extract::label;
use pyo3::prelude::*;

use finstack_quant_valuations::instruments::fixed_income::bond::pricing::quote_conversions::{
    self, BondWorkoutLadder, BondWorkoutRow,
};

use super::PyBond;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_workout", "BondWorkoutRow")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "BondWorkoutRow",
    frozen
)]
#[derive(Clone)]
pub struct PyBondWorkoutRow {
    /// Inner canonical Rust ladder row.
    pub(crate) inner: BondWorkoutRow,
}

crate::bindings::macros::wire_methods!(
    PyBondWorkoutRow,
    BondWorkoutRow,
    "BondWorkoutRow",
    module = "finstack_quant.valuations.instruments._bond_workout"
);

#[pymethods]
impl PyBondWorkoutRow {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_workout", "BondWorkoutRow.date")]
    #[getter]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.date)
    }
}

crate::bindings::macros::serde_repr!(PyBondWorkoutRow, "BondWorkoutRow");

crate::bindings::macros::py_getters!(PyBondWorkoutRow("BondWorkoutRow", module = "finstack_quant.valuations.instruments._bond_workout") |s| {
    kind -> PyResult<String> = label(&s.inner.kind);

    redemption_price_pct -> f64 = s.inner.redemption_price_pct;

    redemption_amount -> PyMoney = PyMoney::from_inner(s.inner.redemption_amount);

    make_whole -> bool = s.inner.make_whole;

    yield_rate -> Option<f64> = s.inner.yield_rate;

    i_spread -> Option<f64> = s.inner.i_spread;

    is_worst -> bool = s.inner.is_worst;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_workout", "BondWorkoutLadder")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "BondWorkoutLadder",
    frozen
)]
#[derive(Clone)]
pub struct PyBondWorkoutLadder {
    /// Inner canonical Rust ladder.
    pub(crate) inner: BondWorkoutLadder,
}

crate::bindings::macros::plot_accessor!(
    PyBondWorkoutLadder,
    "BondWorkoutLadder",
    module = "finstack_quant.valuations.instruments._bond_workout"
);

crate::bindings::macros::wire_methods!(
    PyBondWorkoutLadder,
    BondWorkoutLadder,
    "BondWorkoutLadder",
    module = "finstack_quant.valuations.instruments._bond_workout"
);

#[pymethods]
impl PyBondWorkoutLadder {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_workout", "BondWorkoutLadder.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_workout", "BondWorkoutLadder.quote_date")]
    #[getter]
    fn quote_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.quote_date)
    }

    fn __repr__(&self) -> String {
        format!(
            "BondWorkoutLadder(instrument_id={:?}, clean_price_pct={}, rows={})",
            self.inner.instrument_id,
            self.inner.clean_price_pct,
            self.inner.rows.len()
        )
    }
}

impl PyBondWorkoutLadder {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

crate::bindings::macros::tabular_methods!(
    PyBondWorkoutLadder,
    "BondWorkoutLadder",
    module = "finstack_quant.valuations.instruments._bond_workout"
);

crate::bindings::macros::py_getters!(PyBondWorkoutLadder("BondWorkoutLadder", module = "finstack_quant.valuations.instruments._bond_workout") |s| {
    instrument_id -> String = s.inner.instrument_id.clone();

    clean_price_pct -> f64 = s.inner.clean_price_pct;

    dirty_price -> PyMoney = PyMoney::from_inner(s.inner.dirty_price);

    rows -> Vec<PyBondWorkoutRow> = s
        .inner
        .rows
        .iter()
        .map(|inner| PyBondWorkoutRow { inner: inner.clone() })
        .collect();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_workout", "bond_workout_ladder")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, as_of)")]
fn bond_workout_ladder(
    py: Python<'_>,
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
) -> PyResult<PyBondWorkoutLadder> {
    let market = &market.inner;
    let as_of = py_to_date(as_of)?;
    let bond = &bond.inner;
    let inner = py
        .detach(|| quote_conversions::bond_workout_ladder(bond, market, as_of))
        .map_err(core_to_py)?;
    Ok(PyBondWorkoutLadder { inner })
}

pub(crate) const EXPORTS: &[&str] = &["BondWorkoutLadder", "BondWorkoutRow", "bond_workout_ladder"];

/// Register the workout ladder on the instruments submodule.
pub(crate) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBondWorkoutRow>()?;
    m.add_class::<PyBondWorkoutLadder>()?;
    m.add_function(pyo3::wrap_pyfunction!(bond_workout_ladder, m)?)?;
    Ok(())
}
