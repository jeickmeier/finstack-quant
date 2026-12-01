//! SABR parameter node and 3D volatility cube Python wrappers.

use finstack_quant_core::market_data::surfaces::{
    SabrParameterData, VolCube, VolInterpolationMode,
};
use pyo3::types::PyDict;

use std::sync::Arc;

use pyo3::prelude::*;

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData")]
#[pyclass(
    name = "SabrParameterData",
    module = "finstack_quant.core.market_data",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PySabrParameterData {
    /// Inner Rust parameter node.
    pub(crate) inner: SabrParameterData,
}

impl PySabrParameterData {
    /// Wrap an existing Rust node.
    pub(crate) fn from_inner(inner: SabrParameterData) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PySabrParameterData {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData.__init__")]
    #[new]
    #[pyo3(signature = (alpha, beta, nu, rho, shift=None))]
    fn new(alpha: f64, beta: f64, nu: f64, rho: f64, shift: Option<f64>) -> PyResult<Self> {
        SabrParameterData::new(alpha, beta, nu, rho, shift)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        let shift = self
            .inner
            .shift()
            .map_or_else(|| "None".to_string(), |s| s.to_string());
        format!(
            "SabrParameterData(alpha={}, beta={}, rho={}, nu={}, shift={})",
            self.inner.alpha(),
            self.inner.beta(),
            self.inner.rho(),
            self.inner.nu(),
            shift
        )
    }
}

crate::bindings::macros::py_getters!(PySabrParameterData |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData.alpha")]
    alpha -> f64 = s.inner.alpha();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData.beta")]
    beta -> f64 = s.inner.beta();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData.rho")]
    rho -> f64 = s.inner.rho();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData.nu")]
    nu -> f64 = s.inner.nu();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData.shift")]
    shift -> Option<f64> = s.inner.shift();
});

wire_methods!(
    PySabrParameterData,
    SabrParameterData,
    "SabrParameterData",
    module = "finstack_quant.core.market_data._curves.vol_cube"
);

/// Parse one cube node: a ``SabrParameterData`` or a dict in the Rust
/// ``SabrParameterData`` wire shape (``alpha``, ``beta``, ``rho``, ``nu`` and
/// optional ``shift``).
///
/// The Rust wire decoder rejects missing keys, unknown keys, and invalid
/// parameters. The shared Python JSON bridge rejects non-finite numbers.
fn extract_sabr_node(obj: &Bound<'_, PyAny>, idx: usize) -> PyResult<SabrParameterData> {
    if let Ok(typed) = obj.extract::<PyRef<'_, PySabrParameterData>>() {
        return Ok(typed.inner);
    }
    if !obj.is_instance_of::<PyDict>() {
        return Err(crate::errors::type_error(format!(
            "params_row_major[{idx}]: expected SabrParameterData or dict"
        )));
    }
    py_to_serde(obj.py(), obj, &format!("params_row_major[{idx}]"))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube")]
#[pyclass(
    name = "VolCube",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyVolCube {
    /// Shared Rust cube.
    pub(crate) inner: Arc<VolCube>,
}

impl PyVolCube {
    /// Build from an existing `Arc<VolCube>`.
    pub(crate) fn from_inner(inner: Arc<VolCube>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyVolCube {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.__init__")]
    #[new]
    #[pyo3(signature = (id, expiries, tenors, params_row_major, forwards_row_major, interpolation_mode=None))]
    fn new(
        id: &str,
        expiries: Vec<f64>,
        tenors: Vec<f64>,
        params_row_major: Vec<Bound<'_, PyAny>>,
        forwards_row_major: Vec<f64>,
        interpolation_mode: Option<&str>,
    ) -> PyResult<Self> {
        let mode: Option<VolInterpolationMode> = interpolation_mode
            .map(|m| crate::bindings::extract::parse_label(m, "interpolation_mode"))
            .transpose()?;

        let sabr_params: Vec<SabrParameterData> = params_row_major
            .iter()
            .enumerate()
            .map(|(i, node)| extract_sabr_node(node, i))
            .collect::<PyResult<Vec<_>>>()?;

        let mut cube =
            VolCube::from_grid(id, &expiries, &tenors, &sabr_params, &forwards_row_major)
                .map_err(core_to_py)?;
        if let Some(mode) = mode {
            cube = cube.with_interpolation_mode(mode);
        }

        Ok(Self {
            inner: Arc::new(cube),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.params_at")]
    #[pyo3(text_signature = "($self, exp_idx, tenor_idx)")]
    fn params_at(&self, exp_idx: usize, tenor_idx: usize) -> PyResult<PySabrParameterData> {
        self.inner
            .params_at(exp_idx, tenor_idx)
            .map(|params| PySabrParameterData::from_inner(*params))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.forward_at")]
    #[pyo3(text_signature = "($self, exp_idx, tenor_idx)")]
    fn forward_at(&self, exp_idx: usize, tenor_idx: usize) -> PyResult<f64> {
        self.inner
            .forward_at(exp_idx, tenor_idx)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.params")]
    #[getter]
    fn params(&self) -> Vec<PySabrParameterData> {
        self.inner
            .params()
            .iter()
            .copied()
            .map(PySabrParameterData::from_inner)
            .collect()
    }

    fn __repr__(&self) -> String {
        let (n_exp, n_ten) = self.inner.grid_shape();
        format!(
            "VolCube(id='{}', grid_shape=({}, {}))",
            self.inner.id().as_str(),
            n_exp,
            n_ten
        )
    }
}

crate::bindings::macros::py_getters!(PyVolCube |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.expiries")]
    expiries -> Vec<f64> = s.inner.expiries().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.tenors")]
    tenors -> Vec<f64> = s.inner.tenors().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.forwards")]
    forwards -> Vec<f64> = s.inner.forwards().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.grid_shape")]
    grid_shape -> (usize, usize) = s.inner.grid_shape();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.interpolation_mode")]
    interpolation_mode -> PyResult<String> = crate::bindings::extract::label(&s.inner.interpolation_mode());
});

impl PyVolCube {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        type Node<'a> = (f64, f64, &'a SabrParameterData, f64);
        let nodes: Vec<Node<'_>> = self.inner.nodes().collect();
        let column = |f: &dyn Fn(&Node<'_>) -> f64| -> Vec<f64> { nodes.iter().map(f).collect() };
        TableBuilder::new()
            .f64("expiry", column(&|n| n.0))?
            .f64("tenor", column(&|n| n.1))?
            .f64("alpha", column(&|n| n.2.alpha()))?
            .f64("beta", column(&|n| n.2.beta()))?
            .f64("rho", column(&|n| n.2.rho()))?
            .f64("nu", column(&|n| n.2.nu()))?
            .nullable_f64("shift", nodes.iter().map(|n| n.2.shift()).collect())?
            .f64("forward", column(&|n| n.3))?
            .build()
    }
}

tabular_methods!(
    PyVolCube,
    "VolCube",
    module = "finstack_quant.core.market_data._curves.vol_cube"
);
wire_methods!(
    PyVolCube,
    VolCube,
    "VolCube",
    module = "finstack_quant.core.market_data._curves.vol_cube",
    arc
);
