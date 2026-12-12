//! Volatility surface Python wrapper and grid extraction helpers.

use crate::bindings::dataframe_utils::real;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use pyo3::types::{PyDict, PyString};

use std::sync::Arc;

use pyo3::prelude::*;

use super::helpers::{CurveOptions, extract_expiry_clock, parse_option};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::extract_f64_vec;
use crate::bindings::extract::parse_label;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::core_to_py;

enum VolGrid {
    Flat(Vec<f64>),
    Matrix {
        flat: Vec<f64>,
        rows: usize,
        cols: usize,
    },
    Rows(Vec<Vec<f64>>),
}

/// Preserve rectangular 2D buffers flat and nested Python rows until shape validation.
fn extract_vol_grid(obj: &Bound<'_, PyAny>) -> PyResult<VolGrid> {
    use crate::bindings::dataframe_utils::{
        NumericSequence, extract_2d_f64, extract_numeric_sequence,
    };
    use numpy::PyUntypedArrayMethods;

    let is_flat_array = obj
        .cast::<numpy::PyUntypedArray>()
        .is_ok_and(|array| array.ndim() == 1);
    if !is_flat_array && let Some((flat, rows, cols)) = extract_2d_f64(obj, "vols")? {
        return Ok(VolGrid::Matrix { flat, rows, cols });
    }

    Ok(match extract_numeric_sequence(obj, "vols")? {
        NumericSequence::Flat(values) => VolGrid::Flat(values),
        NumericSequence::Rows(rows) => VolGrid::Rows(rows),
    })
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
        let grid = match extract_vol_grid(vols)? {
            VolGrid::Flat(values) => Ok(values),
            VolGrid::Matrix { flat, rows, cols } => {
                if rows != expiries.len() {
                    return Err(crate::errors::value_error(format!(
                        "vol_rows has {rows} rows but expiries has {} entries",
                        expiries.len()
                    )));
                }
                if rows > 0 && cols != secondary_values.len() {
                    return Err(crate::errors::value_error(format!(
                        "vol_rows[0] has {cols} entries but secondary_values has {}",
                        secondary_values.len()
                    )));
                }
                Ok(flat)
            }
            VolGrid::Rows(rows) => Err(rows),
        };
        let surface = match grid {
            Ok(values) => VolSurface::from_grid(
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
            Err(rows) => {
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
wire_methods!(
    PyVolSurface,
    VolSurface,
    "VolSurface",
    module = "finstack_quant.core.market_data._curves.vol_surface",
    arc
);
