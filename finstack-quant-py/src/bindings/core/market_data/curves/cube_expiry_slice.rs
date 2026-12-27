//! Fixed-expiry SABR cube data, with an explicit tenor axis.

use std::sync::Arc;

use finstack_quant_core::market_data::surfaces::VolCubeExpirySlice;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use pyo3::prelude::*;

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.cube_expiry_slice", "VolCubeExpirySlice")]
#[pyclass(
    name = "VolCubeExpirySlice",
    module = "finstack_quant.core.market_data",
    frozen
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
        expiry: &Bound<'_, PyAny>,
        tenors: &Bound<'_, PyAny>,
        strikes: &Bound<'_, PyAny>,
        vols: &Bound<'_, PyAny>,
        quote_type: &str,
        displacements: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        use crate::bindings::dataframe_utils::{extract_f64_vec, extract_real_f64};
        let expiry = extract_real_f64(expiry, "expiry")?;
        let tenors = extract_f64_vec(tenors, "tenors")?;
        let strikes = extract_f64_vec(strikes, "strikes")?;
        let vols = extract_f64_vec(vols, "vols")?;
        let displacements = displacements
            .map(|d| extract_f64_vec(d, "displacements"))
            .transpose()?;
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
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyVolCubeExpirySlice,
    "VolCubeExpirySlice",
    module = "finstack_quant.core.market_data._curves.cube_expiry_slice"
);
plot_accessor!(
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
