//! Volatility surface Python wrapper and grid extraction helpers.

use finstack_quant_core::market_data::surfaces::{VolGridOpts, VolSurface};
use pyo3::types::{PyDict, PyString};

use std::sync::Arc;

use pyo3::prelude::*;

use super::helpers::{CurveOptions, columns_to_arrow_table, extract_expiry_clock, parse_option};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::extract_f64_vec;
use crate::bindings::extract::parse_label;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::errors::core_to_py;

pub(super) use crate::bindings::dataframe_utils::NumericSequence as VolInput;

/// Preserve nested rows until the canonical Rust constructor validates their shape.
pub(super) fn extract_vol_grid(obj: &Bound<'_, PyAny>) -> PyResult<VolInput> {
    use crate::bindings::dataframe_utils::{extract_2d_f64, extract_numeric_sequence};
    use numpy::PyUntypedArrayMethods;

    let is_flat_array = obj
        .cast::<numpy::PyUntypedArray>()
        .is_ok_and(|array| array.ndim() == 1);
    if !is_flat_array && let Some((flat, rows, cols)) = extract_2d_f64(obj, "vols")? {
        let values = if cols == 0 {
            vec![Vec::new(); rows]
        } else {
            flat.chunks_exact(cols).map(<[f64]>::to_vec).collect()
        };
        return Ok(VolInput::Rows(values));
    }

    extract_numeric_sequence(obj, "vols")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface")]
#[pyclass(
    name = "VolSurface",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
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
        let grid = extract_vol_grid(vols)?;
        let surface = match grid {
            VolInput::Flat(values) => VolSurface::from_grid(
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
            .map(|surface| match expiry_clock {
                Some(clock) => surface.with_expiry_clock(clock),
                None => surface,
            }),
            VolInput::Rows(rows) => {
                let mut builder = VolSurface::builder(id)
                    .expiries(&expiries)
                    .secondary_values(&secondary_values)
                    .secondary_axis(secondary_axis)
                    .interpolation_mode(interpolation_mode)
                    .quote_type(quote_type)
                    .rows(&rows);
                if let Some(shifts) = displacements.as_deref() {
                    builder = builder.displacements(shifts);
                }
                if let Some(clock) = expiry_clock {
                    builder = builder.expiry_clock(clock);
                }
                builder.build()
            }
        }
        .map_err(core_to_py)?;

        Ok(Self {
            inner: Arc::new(surface),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.vols")]
    #[getter]
    fn vols(&self) -> Vec<Vec<f64>> {
        let n_secondary = self.inner.secondary_values().len().max(1);
        self.inner
            .vols()
            .chunks(n_secondary)
            .map(<[f64]>::to_vec)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.expiry_clock")]
    #[getter]
    fn expiry_clock(&self) -> Option<crate::bindings::core::dates::daycount::PyVolatilityClock> {
        self.inner
            .expiry_clock()
            .cloned()
            .map(crate::bindings::core::dates::daycount::PyVolatilityClock::from_inner)
    }

    fn __repr__(&self) -> String {
        let (n_exp, n_strk) = self.inner.grid_shape();
        format!(
            "VolSurface(id='{}', grid_shape=({}, {}), secondary_axis='{}', quote_type='{}')",
            self.inner.id().as_str(),
            n_exp,
            n_strk,
            self.inner.secondary_axis(),
            self.inner.quote_type()
        )
    }
}

crate::bindings::macros::py_getters!(PyVolSurface |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.expiries")]
    expiries -> Vec<f64> = s.inner.expiries().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.secondary_values")]
    secondary_values -> Vec<f64> = s.inner.secondary_values().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.secondary_axis")]
    secondary_axis -> String = s.inner.secondary_axis().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.quote_type")]
    quote_type -> String = s.inner.quote_type().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.displacements")]
    displacements -> Option<Vec<f64>> = s.inner.displacements().map(<[f64]>::to_vec);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.interpolation_mode")]
    interpolation_mode -> PyResult<String> = crate::bindings::extract::label(&s.inner.interpolation_mode());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.vol_surface", "VolSurface.grid_shape")]
    grid_shape -> (usize, usize) = s.inner.grid_shape();
});

impl PyVolSurface {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let (expiry, (secondary_value, vol)): (Vec<f64>, (Vec<f64>, Vec<f64>)) = self
            .inner
            .grid_points()
            .map(|(expiry, secondary_value, vol)| (expiry, (secondary_value, vol)))
            .unzip();
        columns_to_arrow_table([
            ("expiry", expiry),
            ("secondary_value", secondary_value),
            ("vol", vol),
        ])
    }
}

tabular_methods!(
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
