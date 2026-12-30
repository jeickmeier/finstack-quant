//! Typed convertible spot ladder (`ConvertibleSpotLadder`, `ConvertibleSpotRow`).

use crate::bindings::extract::label;
use pyo3::prelude::*;

use finstack_quant_valuations::instruments::fixed_income::convertible::{
    self, ConvertibleSpotLadder, ConvertibleSpotRow,
};

use super::convertible::PyConvertibleBond;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible_spot_ladder", "ConvertibleSpotRow")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "ConvertibleSpotRow",
    frozen
)]
#[derive(Clone)]
pub struct PyConvertibleSpotRow {
    /// Inner canonical Rust ladder row.
    pub(crate) inner: ConvertibleSpotRow,
}

crate::bindings::macros::wire_methods!(
    PyConvertibleSpotRow,
    ConvertibleSpotRow,
    "ConvertibleSpotRow",
    module = "finstack_quant.valuations.instruments._convertible_spot_ladder"
);

#[pymethods]
impl PyConvertibleSpotRow {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible_spot_ladder", "ConvertibleSpotRow.regime")]
    #[getter]
    fn regime(&self) -> PyResult<Option<String>> {
        self.inner.regime.as_ref().map(label).transpose()
    }
}

crate::bindings::macros::serde_repr!(PyConvertibleSpotRow, "ConvertibleSpotRow");

crate::bindings::macros::py_getters!(PyConvertibleSpotRow("ConvertibleSpotRow", module = "finstack_quant.valuations.instruments._convertible_spot_ladder") |s| {
    spot -> f64 = s.inner.spot;

    is_market_spot -> bool = s.inner.is_market_spot;

    price -> f64 = s.inner.price;

    delta -> Option<f64> = s.inner.delta;

    hedge_ratio -> Option<f64> = s.inner.hedge_ratio;

    conversion_value -> f64 = s.inner.conversion_value;

    parity -> f64 = s.inner.parity;

    conversion_premium -> Option<f64> = s.inner.conversion_premium;

    bond_floor -> f64 = s.inner.bond_floor;

    pnl -> f64 = s.inner.pnl;

    hedge_pnl -> Option<f64> = s.inner.hedge_pnl;

    hedged_pnl -> Option<f64> = s.inner.hedged_pnl;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible_spot_ladder", "ConvertibleSpotLadder")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "ConvertibleSpotLadder",
    frozen
)]
#[derive(Clone)]
pub struct PyConvertibleSpotLadder {
    /// Inner canonical Rust ladder.
    pub(crate) inner: ConvertibleSpotLadder,
}

crate::bindings::macros::plot_accessor!(
    PyConvertibleSpotLadder,
    "ConvertibleSpotLadder",
    module = "finstack_quant.valuations.instruments._convertible_spot_ladder"
);

crate::bindings::macros::wire_methods!(
    PyConvertibleSpotLadder,
    ConvertibleSpotLadder,
    "ConvertibleSpotLadder",
    module = "finstack_quant.valuations.instruments._convertible_spot_ladder"
);

#[pymethods]
impl PyConvertibleSpotLadder {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible_spot_ladder", "ConvertibleSpotLadder.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible_spot_ladder", "ConvertibleSpotLadder.change_from")]
    #[pyo3(text_signature = "($self, base)")]
    fn change_from(&self, base: PyRef<'_, PyConvertibleSpotLadder>) -> PyResult<PyArrowTable> {
        let table = self.inner.change_from(&base.inner).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "ConvertibleSpotLadder(instrument_id={:?}, market_spot={}, rows={})",
            self.inner.instrument_id,
            self.inner.market_spot,
            self.inner.rows.len()
        )
    }
}

impl PyConvertibleSpotLadder {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

crate::bindings::macros::tabular_methods!(
    PyConvertibleSpotLadder,
    "ConvertibleSpotLadder",
    module = "finstack_quant.valuations.instruments._convertible_spot_ladder"
);

crate::bindings::macros::py_getters!(PyConvertibleSpotLadder("ConvertibleSpotLadder", module = "finstack_quant.valuations.instruments._convertible_spot_ladder") |s| {
    instrument_id -> String = s.inner.instrument_id.clone();

    currency -> String = s.inner.currency.to_string();

    market_spot -> f64 = s.inner.market_spot;

    rows -> Vec<PyConvertibleSpotRow> = s
        .inner
        .rows
        .iter()
        .map(|inner| PyConvertibleSpotRow { inner: inner.clone() })
        .collect();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible_spot_ladder", "convertible_spot_ladder")]
#[pyfunction]
#[pyo3(signature = (bond, market, as_of, spots=None, model=None), text_signature = "(bond, market, as_of, spots=None, model=None)")]
fn convertible_spot_ladder(
    py: Python<'_>,
    bond: PyRef<'_, PyConvertibleBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    spots: Option<Vec<f64>>,
    model: Option<&str>,
) -> PyResult<PyConvertibleSpotLadder> {
    let model = model
        .map(finstack_quant_valuations::pricer::parse_model_key)
        .transpose()
        .map_err(core_to_py)?;
    let market = &market.inner;
    let as_of = py_to_date(as_of)?;
    let bond = &bond.inner;
    let inner = py
        .detach(|| {
            convertible::convertible_spot_ladder(bond, market, as_of, spots.as_deref(), model)
        })
        .map_err(core_to_py)?;
    Ok(PyConvertibleSpotLadder { inner })
}

pub(crate) const EXPORTS: &[&str] = &[
    "ConvertibleSpotLadder",
    "ConvertibleSpotRow",
    "convertible_spot_ladder",
];

/// Register the spot ladder on the instruments submodule.
pub(crate) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyConvertibleSpotRow>()?;
    m.add_class::<PyConvertibleSpotLadder>()?;
    m.add_function(pyo3::wrap_pyfunction!(convertible_spot_ladder, m)?)?;
    Ok(())
}
