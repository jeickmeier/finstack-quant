//! Python bindings for `finstack_quant_core::market_data::term_structures` curve types.

pub mod credit;
mod cube_expiry_slice;
pub mod discount;
pub mod forward;
pub mod fx_vol_surface;
pub mod hazard;
pub(crate) mod helpers;
pub mod inflation;
pub mod price;
pub mod vol_cube;
pub mod vol_surface;

pub use credit::{PyBaseCorrelationCurve, PyCreditIndexData, PyCreditIndexState};
pub use cube_expiry_slice::PyVolCubeExpirySlice;
pub use discount::PyDiscountCurve;
pub use forward::PyForwardCurve;
pub use fx_vol_surface::PyFxDeltaVolSurface;
pub use hazard::PyHazardCurve;
pub use inflation::PyInflationCurve;
pub use price::PyPriceCurve;
pub use vol_cube::{PySabrParameterData, PyVolCube};
pub use vol_surface::PyVolSurface;

use pyo3::prelude::*;

pub(super) const EXPORTS: &[&str] = &[
    "BaseCorrelationCurve",
    "CreditIndexData",
    "CreditIndexState",
    "DiscountCurve",
    "ForwardCurve",
    "FxDeltaVolSurface",
    "HazardCurve",
    "InflationCurve",
    "PriceCurve",
    "SabrParameterData",
    "VolCube",
    "VolCubeExpirySlice",
    "VolSurface",
];

/// Register curve and surface classes on `finstack_quant.core.market_data`.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDiscountCurve>()?;
    m.add_class::<PyForwardCurve>()?;
    m.add_class::<PyHazardCurve>()?;
    m.add_class::<PyBaseCorrelationCurve>()?;
    m.add_class::<PyCreditIndexData>()?;
    m.add_class::<PyCreditIndexState>()?;
    m.add_class::<PyInflationCurve>()?;
    m.add_class::<PyPriceCurve>()?;
    m.add_class::<PyVolSurface>()?;
    m.add_class::<PyFxDeltaVolSurface>()?;
    m.add_class::<PySabrParameterData>()?;
    m.add_class::<PyVolCube>()?;
    m.add_class::<PyVolCubeExpirySlice>()?;
    Ok(())
}
