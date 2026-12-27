//! SABR parameter node and 3D volatility cube Python wrappers.

use crate::bindings::dataframe_utils::{integer, optional_real, real};
use finstack_quant_core::market_data::surfaces::{
    SabrParameterData, VolCube, VolInterpolationMode,
};
use pyo3::types::PyDict;

use std::sync::Arc;

use pyo3::prelude::*;

use crate::bindings::core::dates::daycount::PyVolatilityClock;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "SabrParameterData")]
#[pyclass(
    name = "SabrParameterData",
    module = "finstack_quant.core.market_data",
    frozen,
    eq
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
    fn new(
        #[pyo3(from_py_with = real)] alpha: f64,
        #[pyo3(from_py_with = real)] beta: f64,
        #[pyo3(from_py_with = real)] nu: f64,
        #[pyo3(from_py_with = real)] rho: f64,
        #[pyo3(from_py_with = optional_real)] shift: Option<f64>,
    ) -> PyResult<Self> {
        SabrParameterData::new(alpha, beta, nu, rho, shift)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }
}

serde_repr!(PySabrParameterData, "SabrParameterData");

py_getters!(PySabrParameterData("SabrParameterData", module = "finstack_quant.core.market_data._curves.vol_cube") |s| {
    alpha -> f64 = s.inner.alpha();
    beta -> f64 = s.inner.beta();
    rho -> f64 = s.inner.rho();
    nu -> f64 = s.inner.nu();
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
#[pyclass(name = "VolCube", module = "finstack_quant.core.market_data", frozen)]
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
        expiries: &Bound<'_, PyAny>,
        tenors: &Bound<'_, PyAny>,
        params_row_major: Vec<Bound<'_, PyAny>>,
        forwards_row_major: &Bound<'_, PyAny>,
        interpolation_mode: Option<&str>,
    ) -> PyResult<Self> {
        use crate::bindings::dataframe_utils::extract_f64_vec;
        let expiries = extract_f64_vec(expiries, "expiries")?;
        let tenors = extract_f64_vec(tenors, "tenors")?;
        let forwards_row_major = extract_f64_vec(forwards_row_major, "forwards_row_major")?;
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.with_expiry_clock")]
    fn with_expiry_clock(&self, clock: &PyVolatilityClock) -> Self {
        Self::from_inner(Arc::new(
            self.inner
                .as_ref()
                .clone()
                .with_expiry_clock(clock.inner.clone()),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.params_at")]
    #[pyo3(text_signature = "($self, exp_idx, tenor_idx)")]
    fn params_at(
        &self,
        #[pyo3(from_py_with = integer)] exp_idx: usize,
        #[pyo3(from_py_with = integer)] tenor_idx: usize,
    ) -> PyResult<PySabrParameterData> {
        self.inner
            .params_at(exp_idx, tenor_idx)
            .map(|params| PySabrParameterData::from_inner(*params))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_cube", "VolCube.forward_at")]
    #[pyo3(text_signature = "($self, exp_idx, tenor_idx)")]
    fn forward_at(
        &self,
        #[pyo3(from_py_with = integer)] exp_idx: usize,
        #[pyo3(from_py_with = integer)] tenor_idx: usize,
    ) -> PyResult<f64> {
        self.inner
            .forward_at(exp_idx, tenor_idx)
            .map_err(core_to_py)
    }
}

serde_repr!(PyVolCube, "VolCube", arc);

py_getters!(PyVolCube("VolCube", module = "finstack_quant.core.market_data._curves.vol_cube") |s| {
    id -> &str = s.inner.id().as_str();
    expiries -> Vec<f64> = s.inner.expiries().to_vec();
    expiry_clock -> Option<PyVolatilityClock> = s.inner.expiry_clock().cloned().map(PyVolatilityClock::from_inner);
    tenors -> Vec<f64> = s.inner.tenors().to_vec();
    params -> Vec<PySabrParameterData> = s
        .inner
        .params()
        .iter()
        .copied()
        .map(PySabrParameterData::from_inner)
        .collect();
    forwards -> Vec<f64> = s.inner.forwards().to_vec();
    grid_shape -> (usize, usize) = s.inner.grid_shape();
    interpolation_mode -> PyResult<String> = crate::bindings::extract::label(&s.inner.interpolation_mode());
});

impl PyVolCube {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyVolCube,
    "VolCube",
    module = "finstack_quant.core.market_data._curves.vol_cube"
);
plot_accessor!(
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
