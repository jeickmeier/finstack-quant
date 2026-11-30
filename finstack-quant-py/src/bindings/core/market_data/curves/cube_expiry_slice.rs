//! Fixed-expiry SABR cube data, with an explicit tenor axis.

use std::sync::Arc;

use finstack_quant_core::market_data::surfaces::VolCubeExpirySlice;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use pyo3::prelude::*;

use super::helpers::columns_to_arrow_table;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.cube_expiry_slice", "VolCubeExpirySlice")]
#[pyclass(
    name = "VolCubeExpirySlice",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyVolCubeExpirySlice {
    pub(crate) inner: Arc<VolCubeExpirySlice>,
}

impl PyVolCubeExpirySlice {
    pub(crate) fn from_inner(inner: Arc<VolCubeExpirySlice>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyVolCubeExpirySlice {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.cube_expiry_slice", "VolCubeExpirySlice.__init__")]
    #[new]
    #[pyo3(signature = (id, expiry, tenors, strikes, vols, *, quote_type, displacements=None))]
    fn new(
        id: &str,
        expiry: f64,
        tenors: Vec<f64>,
        strikes: Vec<f64>,
        vols: Vec<f64>,
        quote_type: &str,
        displacements: Option<Vec<f64>>,
    ) -> PyResult<Self> {
        VolCubeExpirySlice::from_grid(
            id,
            expiry,
            &tenors,
            &strikes,
            &vols,
            quote_type.parse::<VolQuoteType>().map_err(core_to_py)?,
            displacements.as_deref(),
        )
        .map(|slice| Self::from_inner(Arc::new(slice)))
        .map_err(core_to_py)
    }
}

serde_repr!(PyVolCubeExpirySlice, "VolCubeExpirySlice", arc);

py_getters!(PyVolCubeExpirySlice("VolCubeExpirySlice", module = "finstack_quant.core.market_data._curves.cube_expiry_slice") |s| {
    id -> &str = s.inner.id().as_str();
    expiry -> f64 = s.inner.expiry();
    tenors -> Vec<f64> = s.inner.tenors().to_vec();
    strikes -> Vec<f64> = s.inner.strikes().to_vec();
    vols -> Vec<f64> = s.inner.vols().to_vec();
    quote_type -> String = s.inner.quote_type().to_string();
    displacements -> Option<Vec<f64>> = s.inner.displacements().map(<[f64]>::to_vec);
    grid_shape -> (usize, usize) = s.inner.grid_shape();
});

impl PyVolCubeExpirySlice {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let (tenor, (strike, vol)): (Vec<f64>, (Vec<f64>, Vec<f64>)) = self
            .inner
            .grid_points()
            .map(|(tenor, strike, vol)| (tenor, (strike, vol)))
            .unzip();
        columns_to_arrow_table([
            ("expiry", vec![self.inner.expiry(); vol.len()]),
            ("tenor", tenor),
            ("strike", strike),
            ("vol", vol),
        ])
    }
}

tabular_methods!(
    PyVolCubeExpirySlice,
    "VolCubeExpirySlice",
    module = "finstack_quant.core.market_data._curves.cube_expiry_slice"
);
wire_methods!(
    PyVolCubeExpirySlice,
    VolCubeExpirySlice,
    "VolCubeExpirySlice",
    module = "finstack_quant.core.market_data._curves.cube_expiry_slice",
    arc
);
