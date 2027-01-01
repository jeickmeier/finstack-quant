//! Bond-future basis report (`BondFutureBasis`, `BondFutureBasisRow`) and the
//! CME conversion factor.

use pyo3::prelude::*;

use finstack_quant_valuations::instruments::fixed_income::bond_future::{
    self, BondFutureBasis, BondFutureBasisRow, UstContract,
};

use super::PyBond;
use super::bond_future::PyBondFuture;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_future_basis", "BondFutureBasisRow")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "BondFutureBasisRow",
    frozen
)]
#[derive(Clone)]
pub struct PyBondFutureBasisRow {
    /// Inner canonical Rust row.
    pub(crate) inner: BondFutureBasisRow,
}

crate::bindings::macros::wire_methods!(
    PyBondFutureBasisRow,
    BondFutureBasisRow,
    "BondFutureBasisRow",
    module = "finstack_quant.valuations.instruments._bond_future_basis"
);

crate::bindings::macros::serde_repr!(PyBondFutureBasisRow, "BondFutureBasisRow");

crate::bindings::macros::py_getters!(PyBondFutureBasisRow("BondFutureBasisRow", module = "finstack_quant.valuations.instruments._bond_future_basis") |s| {
    bond_id -> String = s.inner.bond_id.clone();

    clean_price -> f64 = s.inner.clean_price;

    dirty_price -> f64 = s.inner.dirty_price;

    conversion_factor -> f64 = s.inner.conversion_factor;

    invoice_price -> f64 = s.inner.invoice_price;

    gross_basis -> f64 = s.inner.gross_basis;

    carry -> f64 = s.inner.carry;

    net_basis -> f64 = s.inner.net_basis;

    implied_repo -> Option<f64> = s.inner.implied_repo;

    is_ctd -> bool = s.inner.is_ctd;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_future_basis", "BondFutureBasis")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "BondFutureBasis",
    frozen
)]
#[derive(Clone)]
pub struct PyBondFutureBasis {
    /// Inner canonical Rust report.
    pub(crate) inner: BondFutureBasis,
}

crate::bindings::macros::wire_methods!(
    PyBondFutureBasis,
    BondFutureBasis,
    "BondFutureBasis",
    module = "finstack_quant.valuations.instruments._bond_future_basis"
);

#[pymethods]
impl PyBondFutureBasis {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_future_basis", "BondFutureBasis.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_future_basis", "BondFutureBasis.delivery_date")]
    #[getter]
    fn delivery_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.delivery_date)
    }

    fn __repr__(&self) -> String {
        format!(
            "BondFutureBasis(instrument_id={:?}, futures_price={}, ctd_bond_id={:?}, rows={})",
            self.inner.instrument_id,
            self.inner.futures_price,
            self.inner.ctd_bond_id,
            self.inner.rows.len()
        )
    }
}

impl PyBondFutureBasis {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

crate::bindings::macros::tabular_methods!(
    PyBondFutureBasis,
    "BondFutureBasis",
    module = "finstack_quant.valuations.instruments._bond_future_basis"
);

crate::bindings::macros::py_getters!(PyBondFutureBasis("BondFutureBasis", module = "finstack_quant.valuations.instruments._bond_future_basis") |s| {
    instrument_id -> String = s.inner.instrument_id.clone();

    futures_price -> f64 = s.inner.futures_price;

    ctd_bond_id -> String = s.inner.ctd_bond_id.clone();

    rows -> Vec<PyBondFutureBasisRow> = s
        .inner
        .rows
        .iter()
        .map(|inner| PyBondFutureBasisRow { inner: inner.clone() })
        .collect();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_future_basis", "bond_future_basis")]
#[pyfunction]
#[pyo3(text_signature = "(future, market, as_of)")]
fn bond_future_basis(
    py: Python<'_>,
    future: PyRef<'_, PyBondFuture>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
) -> PyResult<PyBondFutureBasis> {
    let as_of = py_to_date(as_of)?;
    let (future, market) = (&future.inner, &market.inner);
    let inner = py
        .detach(|| bond_future::bond_future_basis(future, market, as_of))
        .map_err(core_to_py)?;
    Ok(PyBondFutureBasis { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_future_basis", "ust_conversion_factor")]
#[pyfunction]
#[pyo3(text_signature = "(contract, bond, delivery_month)")]
fn ust_conversion_factor(
    contract: &str,
    bond: PyRef<'_, PyBond>,
    delivery_month: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let contract: UstContract = contract.parse().map_err(core_to_py)?;
    bond_future::ust_conversion_factor(contract, &bond.inner, py_to_date(delivery_month)?)
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_future_basis", "delivery_invoice")]
#[pyfunction]
#[pyo3(
    text_signature = "(future, bond_id, invoice_mark, delivered_face, delivery_date, market, as_of)"
)]
fn delivery_invoice<'py>(
    future: PyRef<'py, PyBondFuture>,
    bond_id: &str,
    invoice_mark: f64,
    delivered_face: f64,
    delivery_date: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = future.py();
    let delivery_date = py_to_date(delivery_date)?;
    let as_of = py_to_date(as_of)?;
    let (future_inner, market_inner) = (&future.inner, &market.inner);
    let invoice = py
        .detach(|| {
            bond_future::delivery_invoice(
                future_inner,
                bond_id,
                invoice_mark,
                delivered_face,
                delivery_date,
                market_inner,
                as_of,
            )
        })
        .map_err(core_to_py)?;
    crate::bindings::json_bridge::serde_to_py(py, &invoice)
}

pub(crate) const EXPORTS: &[&str] = &[
    "BondFutureBasis",
    "BondFutureBasisRow",
    "bond_future_basis",
    "delivery_invoice",
    "ust_conversion_factor",
];

/// Register the basis report and conversion factor on the instruments submodule.
pub(crate) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBondFutureBasisRow>()?;
    m.add_class::<PyBondFutureBasis>()?;
    m.add_function(pyo3::wrap_pyfunction!(bond_future_basis, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(delivery_invoice, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(ust_conversion_factor, m)?)?;
    Ok(())
}
