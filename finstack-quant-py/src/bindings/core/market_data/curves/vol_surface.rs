//! Volatility surface Python wrapper and grid extraction helpers.

use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use numpy::{PyUntypedArray, PyUntypedArrayMethods};
use pyo3::types::{PyDict, PyString};

use std::sync::Arc;

use pyo3::prelude::*;

use super::helpers::{CurveOptions, extract_expiry_clock, parse_option};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{
    NumericSequence, extract_2d_f64, extract_f64_vec, extract_numeric_sequence, real,
};
use crate::bindings::extract::parse_label;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::matrix_input::flatten_rectangular_rows;
use crate::errors::{core_to_py, value_error};

/// Check both axes for matrix inputs. Rust checks the length of flat inputs.
fn extract_vol_grid(
    obj: &Bound<'_, PyAny>,
    expiries: usize,
    secondary: usize,
) -> PyResult<Vec<f64>> {
    let is_flat_array = obj
        .cast::<PyUntypedArray>()
        .is_ok_and(|array| array.ndim() == 1);
    let (flat, rows, cols) = if !is_flat_array && let Some(grid) = extract_2d_f64(obj, "vols")? {
        grid
    } else {
        match extract_numeric_sequence(obj, "vols")? {
            NumericSequence::Flat(values) => return Ok(values),
            NumericSequence::Rows(rows) => flatten_rectangular_rows(rows, "vol_rows")?,
        }
    };
    if (rows, cols) != (expiries, secondary) {
        return Err(value_error(format!(
            "vol_rows has shape ({rows}, {cols}), expected ({expiries}, {secondary})"
        )));
    }
    Ok(flat)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface")]
#[pyclass(
    name = "VolSurface",
    module = "finstack_quant.core.market_data",
    frozen
)]
#[derive(Clone)]
pub struct PyVolSurface {
    /// Shared Rust surface.
    pub(crate) inner: Arc<VolSurface>,
}

impl PyVolSurface {
    /// Build from an existing `Arc<VolSurface>`.
    pub(crate) fn from_inner(inner: Arc<VolSurface>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyVolSurface {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.__init__")]
    #[new]
    #[pyo3(
        signature = (id, expiries, secondary_values, vols, **options),
        text_signature = "(id, expiries, secondary_values, vols, *, secondary_axis, quote_type, interpolation_mode, displacements=None, expiry_clock=None)"
    )]
    fn new(
        id: &str,
        expiries: &Bound<'_, PyAny>,
        secondary_values: &Bound<'_, PyAny>,
        vols: &Bound<'_, PyAny>,
        options: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("VolSurface", options)?;
        let secondary_axis = options.required("secondary_axis", |obj| {
            parse_label(obj.cast::<PyString>()?.to_str()?, "secondary_axis")
        })?;
        let quote_type = options.required("quote_type", parse_option)?;
        let interpolation_mode = options.required("interpolation_mode", |obj| {
            parse_label(obj.cast::<PyString>()?.to_str()?, "interpolation_mode")
        })?;
        let displacements =
            options.optional("displacements", |obj| extract_f64_vec(obj, "displacements"))?;
        let expiry_clock = options.optional("expiry_clock", extract_expiry_clock)?;
        options.finish()?;

        let expiries = extract_f64_vec(expiries, "expiries")?;
        let secondary_values = extract_f64_vec(secondary_values, "secondary_values")?;
        let values = extract_vol_grid(vols, expiries.len(), secondary_values.len())?;
        let mut surface = VolSurface::from_grid(
            id,
            &expiries,
            &secondary_values,
            &values,
            VolGridOpts {
                secondary_axis,
                quote_type,
                interpolation_mode,
            },
            displacements.as_deref(),
        )
        .map_err(core_to_py)?;
        if let Some(clock) = expiry_clock {
            surface = surface.with_expiry_clock(clock);
        }
        Ok(Self::from_inner(Arc::new(surface)))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.flat")]
    #[staticmethod]
    #[pyo3(
        signature = (id, vol, *, secondary_axis, quote_type),
        text_signature = "(id, vol, *, secondary_axis, quote_type)"
    )]
    fn flat(
        id: &str,
        #[pyo3(from_py_with = real)] vol: f64,
        secondary_axis: &str,
        quote_type: &str,
    ) -> PyResult<Self> {
        let secondary_axis = parse_label::<VolSurfaceAxis>(secondary_axis, "secondary_axis")?;
        let quote_type = quote_type.parse::<VolQuoteType>().map_err(core_to_py)?;
        VolSurface::flat(id, vol, secondary_axis, quote_type)
            .map(|surface| Self::from_inner(Arc::new(surface)))
            .map_err(core_to_py)
    }
}

serde_repr!(PyVolSurface, "VolSurface", arc);

py_getters!(PyVolSurface("VolSurface", module = "finstack_quant.core.market_data._curves.vol_surface") |s| {
    id -> &str = s.inner.id().as_str();
    expiries -> Vec<f64> = s.inner.expiries().to_vec();
    secondary_values -> Vec<f64> = s.inner.secondary_values().to_vec();
    vols -> Vec<Vec<f64>> = {
        let n_secondary = s.inner.secondary_values().len().max(1);
        s.inner.vols().chunks(n_secondary).map(<[f64]>::to_vec).collect()
    };
    secondary_axis -> String = s.inner.secondary_axis().to_string();
    quote_type -> String = s.inner.quote_type().to_string();
    displacements -> Option<Vec<f64>> = s.inner.displacements().map(<[f64]>::to_vec);
    interpolation_mode -> PyResult<String> = crate::bindings::extract::label(&s.inner.interpolation_mode());
    grid_shape -> (usize, usize) = s.inner.grid_shape();
    is_flat -> bool = s.inner.is_flat();
    expiry_clock -> Option<crate::bindings::core::dates::daycount::PyVolatilityClock> = s
        .inner
        .expiry_clock()
        .cloned()
        .map(crate::bindings::core::dates::daycount::PyVolatilityClock::from_inner);
});

impl PyVolSurface {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyVolSurface,
    "VolSurface",
    module = "finstack_quant.core.market_data._curves.vol_surface"
);
plot_accessor!(
    PyVolSurface,
    "VolSurface",
    module = "finstack_quant.core.market_data._curves.vol_surface"
);
wire_methods!(
    PyVolSurface,
    VolSurface,
    "VolSurface",
    module = "finstack_quant.core.market_data._curves.vol_surface",
    arc
);
